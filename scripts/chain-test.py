"""Disposable regtest indexer with loopback-only TLS frontends."""

import asyncio
import json
import os
from pathlib import Path
import ssl
import subprocess
import tempfile
from contextlib import AsyncExitStack


async def main(root, stack):
    async def launch(*args):
        child = await asyncio.create_subprocess_exec(*args, cwd=root)

        async def stop():
            if child.returncode is None:
                child.kill()
            await child.wait()

        stack.push_async_callback(stop)
        return child

    def port():
        import socket

        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            return sock.getsockname()[1]

    rpc, http, tcp, metrics = [port() for _ in range(4)]
    opts = ["-regtest", f"-datadir={root}", f"-rpcport={rpc}"]
    await launch(
        "bitcoind",
        *opts,
        "-listen=0",
        "-connect=0",
        "-dnsseed=0",
        "-txindex=1",
        "-printtoconsole=0",
    )

    def core(*args):
        return subprocess.check_output(
            ["bitcoin-cli", *opts, "-rpcwait", "-rpcwaittimeout=30", *args], text=True
        ).strip()

    address = "mipcBbFg9gMiCh81Kj8tqqdgoZub1ZJRfn"
    block = json.loads(core("generatetoaddress", "105", address))[0]
    txid = json.loads(core("getblock", block))["tx"][0]
    index = await launch(
        "env",
        "LD_PRELOAD=" + os.environ["ELECTRS_CXX"],
        "electrs",
        "--network",
        "regtest",
        "--daemon-dir",
        str(root),
        "--daemon-rpc-addr",
        f"127.0.0.1:{rpc}",
        "--http-addr",
        f"127.0.0.1:{http}",
        "--electrum-rpc-addr",
        f"127.0.0.1:{tcp}",
        "--monitoring-addr",
        f"127.0.0.1:{metrics}",
    )
    for _ in range(120):
        if index.returncode is not None:
            raise RuntimeError(f"electrs exited {index.returncode}")
        try:
            r, w = await asyncio.open_connection("127.0.0.1", http)
            w.write(f"GET /tx/{txid}/raw HTTP/1.0\r\nHost: localhost\r\n\r\n".encode())
            ready = b" 200 " in await r.readline()
            w.close()
            if ready:
                break
        except ConnectionRefusedError:
            pass
        await asyncio.sleep(0.5)
    else:
        raise TimeoutError("electrs did not index regtest block")

    cert, key = root / "test.pem", root / "test.key"
    subprocess.run(
        [
            "openssl",
            "req",
            "-x509",
            "-newkey",
            "ec",
            "-pkeyopt",
            "ec_paramgen_curve:P-256",
            "-nodes",
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
            "-addext",
            "basicConstraints=CA:FALSE",
            "-keyout",
            key,
            "-out",
            cert,
        ],
        check=True,
    )
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(cert, key)

    async def pump(reader, writer):
        try:
            while data := await reader.read(65536):
                writer.write(data)
                await writer.drain()
        finally:
            writer.close()

    async def proxy(reader, writer, backend):
        r, w = await asyncio.open_connection("127.0.0.1", backend)
        await asyncio.gather(pump(reader, w), pump(r, writer))

    async def frontend(backend):
        server = await asyncio.start_server(
            lambda r, w: proxy(r, w, backend), "127.0.0.1", 0, ssl=ctx
        )
        stack.callback(server.close)
        return str(server.sockets[0].getsockname()[1])

    env = dict(
        os.environ,
        POCKET_TEST_CERT=str(cert),
        POCKET_TEST_TX=txid,
        POCKET_TEST_HTTP=await frontend(http),
        POCKET_TEST_TCP=await frontend(tcp),
    )
    status = await (
        await asyncio.create_subprocess_exec(
            "cargo",
            "test",
            "--locked",
            "--lib",
            "indexed_regtest",
            "--",
            "--ignored",
            "--nocapture",
            env=env,
        )
    ).wait()
    if status:
        raise SystemExit(status)


async def run():
    async with AsyncExitStack() as stack:
        root = stack.enter_context(tempfile.TemporaryDirectory())
        await main(Path(root), stack)


asyncio.run(run())
