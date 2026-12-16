use pocket::Wallet;
use qrcode::{EcLevel, QrCode, render::svg};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
};
use zeroize::Zeroizing;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().collect::<Vec<_>>();
    if args.len() == 4 {
        args.insert(1, "balances".into());
    }
    let [_, mode, endpoint, cert, output]: [String; 5] = args.try_into().map_err(
        |_| "Usage: pair balances|payments https://host:3536 tls.crt output.svg < device.macaroon",
    )?;
    let mut token = Zeroizing::new(String::new());
    io::stdin().read_to_string(&mut token)?;
    let certificate = fs::read_to_string(cert)?;
    let data = Zeroizing::new(match mode.as_str() {
        "payments" => Wallet::spending_code(endpoint, certificate, token.to_string())?,
        "balances" => Wallet::manual(endpoint, certificate, token.to_string())?.pairing_code()?,
        _ => return Err("Choose balances or payments".into()),
    });
    let code = QrCode::with_error_correction_level(data.as_bytes(), EcLevel::L)
        .map_err(|_| "QR payload too large. Use manual pairing.")?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(output)?;
    file.write_all(
        code.render::<svg::Color>()
            .min_dimensions(900, 900)
            .build()
            .as_bytes(),
    )?;
    Ok(())
}
