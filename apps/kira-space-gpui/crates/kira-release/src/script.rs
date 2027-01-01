use crate::consts::{INSTALL_CONTRACT, MAX_SCRIPT_BYTES};

/// A fetched installer runs only within the size limit and with the contract this app speaks, so an
/// incompatible future script fails closed.
pub fn check_script(body: &[u8]) -> Result<(), String> {
    if body.len() > MAX_SCRIPT_BYTES {
        return Err(format!("script exceeds {MAX_SCRIPT_BYTES} bytes"));
    }
    let mut lines = body.splitn(3, |&b| b == b'\n');
    let (Some(first), Some(second)) = (lines.next(), lines.next()) else {
        return Err("script does not start with '#!/bin/sh'".into());
    };
    if first != b"#!/bin/sh" {
        return Err("script does not start with '#!/bin/sh'".into());
    }
    if second != INSTALL_CONTRACT.as_bytes() {
        return Err(format!(
            "script's contract marker is {:?}, want {INSTALL_CONTRACT:?} — this app may be older than the installer it fetched",
            String::from_utf8_lossy(second)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repo_installer_passes_and_one_byte_over_the_limit_does_not() {
        let head = format!("#!/bin/sh\n{INSTALL_CONTRACT}\n").into_bytes();
        assert!(check_script(include_bytes!("../../../../../scripts/install.sh")).is_ok());
        let mut body = head.clone();
        body.resize(MAX_SCRIPT_BYTES, b'#');
        assert!(check_script(&body).is_ok());
        body.push(b'#');
        assert!(check_script(&body).is_err());
        assert!(check_script(b"#!/bin/sh\n# kira-install-contract: 1\n").is_err());
        assert!(check_script(b"#!/bin/bash\n# kira-install-contract: 2\n").is_err());
        assert!(check_script(b"#!/bin/sh").is_err());
    }
}
