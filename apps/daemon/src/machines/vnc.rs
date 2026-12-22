//! Signs in to a VNC server in place of the window, so that its password stays with the daemon. The window then sees a
//! server without one.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::des;

const NONE: u8 = 1;
const PASSWORD: u8 = 2;

/// What a window is sent before the server's own words: the version, that no password is needed, and that this is fine.
pub const WELCOME: &[u8] = b"RFB 003.008\n\x01\x01\0\0\0\0";
/// How much of what the window says is an answer to that: its version, and its choice.
pub const ANSWERED: usize = 13;

/// Leaves the connection where a client says whether it shares the screen.
pub async fn sign_in(
    from: &mut (impl AsyncRead + Unpin),
    to: &mut (impl AsyncWrite + Unpin),
    password: Option<&str>,
) -> Result<(), String> {
    let gone = |it: std::io::Error| format!("the screen went away: {it}");
    let mut version = [0; 12];
    from.read_exact(&mut version).await.map_err(gone)?;
    let version = std::str::from_utf8(&version).ok().and_then(|it| it.strip_prefix("RFB 003."));
    let Some(minor) = version.and_then(|it| it.trim_end().parse::<u32>().ok()) else {
        return Err("this is no VNC server".into());
    };
    // Servers name versions of their own, which they do not mean.
    let minor = match minor {
        8.. => 8,
        7 => 7,
        _ => 3,
    };
    to.write_all(format!("RFB 003.00{minor}\n").as_bytes()).await.map_err(gone)?;
    let offered = if minor == 3 {
        match from.read_u32().await.map_err(gone)? {
            0 => return Err(why(from).await),
            it => vec![it as u8],
        }
    } else {
        match from.read_u8().await.map_err(gone)? {
            0 => return Err(why(from).await),
            count => {
                let mut all = vec![0; count.into()];
                from.read_exact(&mut all).await.map_err(gone)?;
                all
            }
        }
    };
    let password = password.filter(|it| !it.is_empty());
    let kind = match password {
        Some(_) if offered.contains(&PASSWORD) => PASSWORD,
        _ if offered.contains(&NONE) => NONE,
        _ if offered.contains(&PASSWORD) => return Err("the screen asks for a password".into()),
        _ => return Err("the screen asks for a way to sign in that Crucible does not know".into()),
    };
    if minor > 3 {
        to.write_all(&[kind]).await.map_err(gone)?;
    }
    if kind == PASSWORD {
        let mut question = [0; 16];
        from.read_exact(&mut question).await.map_err(gone)?;
        to.write_all(&answer(password.unwrap_or_default(), question)).await.map_err(gone)?;
    }
    to.flush().await.map_err(gone)?;
    // Without a password, only the newest says that this was fine.
    if kind == PASSWORD || minor == 8 {
        match from.read_u32().await.map_err(gone)? {
            0 => {}
            _ if minor == 8 => return Err(why(from).await),
            _ => return Err("the screen did not take the password".into()),
        }
    }
    Ok(())
}

/// The server's own words for why it does not go on.
async fn why(from: &mut (impl AsyncRead + Unpin)) -> String {
    let said = async {
        let length = from.read_u32().await.ok()?.min(500);
        let mut said = vec![0; length as usize];
        from.read_exact(&mut said).await.ok()?;
        Some(String::from_utf8_lossy(&said).trim().to_owned())
    };
    said.await.filter(|it| !it.is_empty()).unwrap_or_else(|| "the screen refused".into())
}

/// The question, encrypted with the first eight letters of the password. VNC takes the bits of each the wrong way round.
fn answer(password: &str, question: [u8; 16]) -> [u8; 16] {
    let mut key = [0; 8];
    for (to, from) in key.iter_mut().zip(password.bytes()) {
        *to = from.reverse_bits();
    }
    let key = u64::from_be_bytes(key);
    let mut out = [0; 16];
    for (to, from) in out.as_chunks_mut::<8>().0.iter_mut().zip(question.as_chunks::<8>().0) {
        *to = des::encrypt(key, u64::from_be_bytes(*from)).to_be_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use tokio::io::duplex;

    use super::*;

    /// Plays the server: sends `said` in turn and gives back what it was told.
    async fn against(said: &[u8], password: Option<&str>) -> (Result<(), String>, Vec<u8>) {
        let (mut server, client) = duplex(4096);
        server.write_all(said).await.unwrap();
        let (mut from, mut to) = tokio::io::split(client);
        let result = sign_in(&mut from, &mut to, password).await;
        drop((from, to));
        let mut told = Vec::new();
        server.read_to_end(&mut told).await.unwrap();
        (result, told)
    }

    #[tokio::test]
    async fn a_password_is_used_where_the_server_wants_one() {
        let question: Vec<u8> = (0..16).collect();
        let newest = [b"RFB 003.008\n\x02\x01\x02".as_slice(), &question, &[0; 4]].concat();
        let (result, told) = against(&newest, Some("secret")).await;
        assert_eq!(result, Ok(()));
        let answer = answer("secret", question.clone().try_into().unwrap());
        assert_eq!(told, [b"RFB 003.008\n\x02".as_slice(), &answer].concat());
        // The oldest version decides by itself, and this one does not like the password.
        let oldest = [b"RFB 003.003\n\0\0\0\x02".as_slice(), &question, &[0, 0, 0, 1]].concat();
        assert!(against(&oldest, Some("secret")).await.0.is_err());
    }

    #[tokio::test]
    async fn a_server_without_a_password_is_entered_and_others_say_why_not() {
        let open = b"RFB 003.008\n\x01\x01\0\0\0\0";
        assert_eq!(against(open, Some("secret")).await, (Ok(()), b"RFB 003.008\n\x01".to_vec()));
        assert_eq!(against(b"RFB 003.007\n\x01\x01", None).await, (Ok(()), b"RFB 003.007\n\x01".to_vec()));
        let wants = against(b"RFB 003.008\n\x01\x02", None).await.0.unwrap_err();
        assert!(wants.contains("password"));
        let locked = against(b"RFB 003.008\n\0\0\0\0\x04busy", None).await.0;
        assert_eq!(locked, Err("busy".into()));
        assert!(against(b"SSH-2.0-OpenSSH_9.9\r\n", None).await.0.is_err());
    }

    #[test]
    fn the_window_reads_the_welcome_as_a_server_without_a_password() {
        let mut session = crucible_client::rfb::Session::new();
        assert_eq!(session.feed(WELCOME), []);
        // What it answers before it says that it shares the screen.
        assert_eq!(session.take_out().len(), ANSWERED + 1);
    }
}
