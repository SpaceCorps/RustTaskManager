//! One look at this computer for a reader somewhere else, which works out the
//! rates from two of them. Nothing here waits between samples.

use rtm_model::RawSnapshot;
use rtm_wire::Contents;
use std::time::SystemTime;

pub fn read(ports: bool) -> crate::Result<String> {
    let mut backend = rtm_platform::backend()?;
    let mut raw = RawSnapshot::default();
    let at = SystemTime::now();
    backend.sample(&mut raw)?;
    let sockets = ports.then(|| backend.connections().map_err(|error| error.to_string()));
    let os = std::env::consts::OS.to_owned();
    let contents = Contents {
        at,
        os,
        info: backend.info(),
        raw,
        volumes: backend.volumes(),
        sockets,
    };
    Ok(rtm_wire::encode(&contents)? + "\n")
}
