use anyhow::{Result, ensure};
use ibcmd_config_apply::postgres_apply;
use ibcmd_sql::sql::postgres::{PgClient, PgTarget};
use std::{
    io::{Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    thread,
};

/// Relay real PostgreSQL traffic unchanged, then disconnect only this owned
/// recovery session immediately before its ConfigSave COPY. Config has already
/// been rewritten inside the real server transaction at this point.
pub fn interrupted_recovery(client_target: &PgTarget, artifact: &std::path::Path) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    ensure!(
        !client_target.verify_full,
        "fault witness requires an owned plaintext loopback cluster"
    );
    let endpoint = (client_target.host.clone(), client_target.port);
    let relay = thread::spawn(move || -> Result<bool> {
        let (mut incoming, _) = listener.accept()?;
        let mut server = TcpStream::connect(endpoint)?;
        let mut header = [0u8; 4];
        incoming.read_exact(&mut header)?;
        let len = usize::try_from(u32::from_be_bytes(header))?;
        ensure!(len >= 4);
        let mut startup = vec![0; len - 4];
        incoming.read_exact(&mut startup)?;
        server.write_all(&header)?;
        server.write_all(&startup)?;
        let mut upstream = server.try_clone()?;
        let mut downstream = incoming.try_clone()?;
        let responses = thread::spawn(move || std::io::copy(&mut upstream, &mut downstream));
        let mut cut = false;
        loop {
            let mut frame = [0u8; 5];
            if incoming.read_exact(&mut frame).is_err() {
                break;
            }
            let len = usize::try_from(u32::from_be_bytes(frame[1..].try_into()?))?;
            ensure!(len >= 4);
            let mut body = vec![0; len - 4];
            incoming.read_exact(&mut body)?;
            if frame[0] == b'Q' && body.starts_with(b"COPY public.\"configsave\"") {
                cut = true;
                break;
            }
            server.write_all(&frame)?;
            server.write_all(&body)?;
        }
        let _ = server.shutdown(Shutdown::Both);
        let _ = incoming.shutdown(Shutdown::Both);
        let _ = responses.join();
        Ok(cut)
    });
    let mut proxy = client_target.clone();
    proxy.host = "127.0.0.1".into();
    proxy.port = port;
    let failed = postgres_apply::recover(&PgClient::new(proxy), artifact);
    ensure!(
        relay.join().unwrap()?,
        "recovery did not reach the injected real-server disconnect"
    );
    ensure!(
        failed.is_err(),
        "interrupted recovery unexpectedly committed"
    );
    Ok(())
}
