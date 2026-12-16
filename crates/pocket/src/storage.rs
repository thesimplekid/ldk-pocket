use super::{PocketError as Error, Wallet, ledger::Book, random};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use std::{io::ErrorKind, path::Path};
use zeroize::Zeroizing;

const TABLE: TableDefinition<u8, &[u8]> = TableDefinition::new("sealed_v1");

// Serialize short database transactions, including between overlapping Android components.
// Never hold the lock across an RPC.
static DB_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn storage_error<T>(_: T) -> Error {
    Error::Storage
}

fn db_exists(path: &str) -> Result<bool, Error> {
    Path::new(path).try_exists().map_err(storage_error)
}

/// Single AES-GCM envelope from Android Keystore, including its 12-byte IV.
#[uniffi::export]
pub fn save_sealed(path: String, sealed: Vec<u8>) -> Result<(), Error> {
    let _guard = DB_LOCK.lock().map_err(storage_error)?;
    if sealed.len() <= 28 {
        return Err(Error::Storage);
    }
    let db = Database::create(path).map_err(storage_error)?;
    let txn = db.begin_write().map_err(storage_error)?;
    {
        let mut table = txn.open_table(TABLE).map_err(storage_error)?;
        table.insert(0, sealed.as_slice()).map_err(storage_error)?;
    }
    txn.commit().map_err(storage_error)
}

#[uniffi::export]
pub fn load_sealed(path: String) -> Result<Option<Vec<u8>>, Error> {
    let _guard = DB_LOCK.lock().map_err(storage_error)?;
    if !db_exists(&path)? {
        return Ok(None);
    }
    let db = Database::open(path).map_err(storage_error)?;
    let read = db.begin_read().map_err(storage_error)?;
    let table = read.open_table(TABLE).map_err(storage_error)?;
    let data = table.get(0).map_err(storage_error)?.ok_or(Error::Storage)?;
    Ok(Some(data.value().to_vec()))
}

fn crypt(key: &[u8; 32]) -> Result<LessSafeKey, Error> {
    Ok(LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, key).map_err(storage_error)?,
    ))
}

fn seal(key: &[u8; 32], book: &Book) -> Result<Vec<u8>, Error> {
    let nonce = random::<12>()?;
    let mut data = Zeroizing::new(serde_json::to_vec(book).map_err(storage_error)?);
    crypt(key)?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(b"pocket.activity.1"),
            &mut *data,
        )
        .map_err(storage_error)?;
    data.extend_from_slice(&nonce);
    Ok(std::mem::take(&mut *data))
}

fn open(key: &[u8; 32], bytes: &[u8]) -> Result<Book, Error> {
    let (data, nonce) = bytes
        .split_at_checked(bytes.len().checked_sub(12).ok_or(Error::Storage)?)
        .ok_or(Error::Storage)?;
    let mut plain = Zeroizing::new(data.to_vec());
    let decoded = crypt(key)?
        .open_in_place(
            Nonce::try_assume_unique_for_key(nonce).map_err(storage_error)?,
            Aad::from(b"pocket.activity.1"),
            &mut plain,
        )
        .map_err(storage_error)?;
    serde_json::from_slice(decoded).map_err(storage_error)
}

impl Wallet {
    pub(crate) fn book_read<T>(
        &self,
        path: &str,
        f: impl FnOnce(&Book) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let _guard = DB_LOCK.lock().map_err(storage_error)?;
        let key = &self.access()?.key;
        let db = Database::open(path).map_err(storage_error)?;
        let tx = db.begin_read().map_err(storage_error)?;
        let table = tx.open_table(TABLE).map_err(storage_error)?;
        let book = match table.get(1).map_err(storage_error)? {
            Some(data) => open(key, data.value())?,
            None => Book::default(),
        };
        f(&book)
    }

    pub(crate) fn book_write<T>(
        &self,
        path: &str,
        f: impl FnOnce(&mut Book) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let _guard = DB_LOCK.lock().map_err(storage_error)?;
        let key = &self.access()?.key;
        let db = Database::open(path).map_err(storage_error)?;
        let tx = db.begin_write().map_err(storage_error)?;
        let (result, changed) = {
            let mut table = tx.open_table(TABLE).map_err(storage_error)?;
            let mut book = match table.get(1).map_err(storage_error)? {
                Some(data) => open(key, data.value())?,
                None => Book::default(),
            };
            let original = book.clone();
            let result = f(&mut book)?;
            let changed = book != original;
            if changed {
                let data = seal(key, &book)?;
                table.insert(1, data.as_slice()).map_err(storage_error)?;
            }
            (result, changed)
        };
        if changed {
            tx.commit().map_err(storage_error)?;
        } else {
            tx.abort().map_err(storage_error)?;
        }
        Ok(result)
    }
}

#[uniffi::export]
pub fn forget_connection(path: String) -> Result<(), Error> {
    let _guard = DB_LOCK.lock().map_err(storage_error)?;
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(Error::Storage),
    }
}

#[uniffi::export]
pub fn read_watch(path: String) -> Result<Option<Vec<u8>>, Error> {
    let _guard = DB_LOCK.lock().map_err(storage_error)?;
    if !db_exists(&path)? {
        return Ok(None);
    }
    let db = Database::open(path).map_err(storage_error)?;
    let tx = db.begin_read().map_err(storage_error)?;
    let table = tx.open_table(TABLE).map_err(storage_error)?;
    Ok(table
        .get(2)
        .map_err(storage_error)?
        .map(|x| x.value().to_vec()))
}

#[uniffi::export]
pub fn replace_watch(
    path: String,
    expected: Option<Vec<u8>>,
    sealed: Option<Vec<u8>>,
) -> Result<bool, Error> {
    let _guard = DB_LOCK.lock().map_err(storage_error)?;
    if !db_exists(&path)? {
        return Ok(false);
    }
    let db = Database::open(path).map_err(storage_error)?;
    let tx = db.begin_write().map_err(storage_error)?;
    {
        let mut table = tx.open_table(TABLE).map_err(storage_error)?;
        if let Some(old) = expected
            && !table
                .get(2)
                .map_err(storage_error)?
                .is_some_and(|v| v.value() == old)
        {
            return Ok(false);
        }
        if let Some(data) = sealed {
            table.insert(2, data.as_slice()).map_err(storage_error)?;
        } else {
            table.remove(2).map_err(storage_error)?;
        }
    }
    tx.commit().map_err(storage_error)?;
    Ok(true)
}
