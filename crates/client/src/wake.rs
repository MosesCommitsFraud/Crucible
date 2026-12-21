//! Wakes a computer that sleeps, by the address of its network card (Wake-on-LAN).

use std::io;
use std::net::{Ipv4Addr, UdpSocket};

/// The port that cards listen on while their computer sleeps.
const PORT: u16 = 9;

/// Six bytes from `a8:a1:59:12:34:56` or `A8-A1-59-12-34-56`.
pub fn parse(address: &str) -> Option<[u8; 6]> {
    let mut bytes = [0; 6];
    let mut parts = address.split([':', '-']);
    for byte in &mut bytes {
        let part = parts.next()?;
        if part.len() != 2 {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(bytes)
}

/// Six times `ff`, then the address sixteen times.
pub fn packet(card: [u8; 6]) -> [u8; 102] {
    let mut packet = [0xff; 102];
    for chunk in packet[6..].as_chunks_mut::<6>().0 {
        *chunk = card;
    }
    packet
}

/// Calls every card in the local network. A computer whose card is not among `addresses` stays asleep. Only reaches
/// computers in the same network as this one.
pub fn wake(addresses: &[String]) -> io::Result<()> {
    let cards: Vec<[u8; 6]> = addresses.iter().filter_map(|it| parse(it)).collect();
    if cards.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "no address of a network card"));
    }
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_broadcast(true)?;
    for card in cards {
        socket.send_to(&packet(card), (Ipv4Addr::BROADCAST, PORT))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_six_bytes_in_either_spelling() {
        let card = [0xa8, 0xa1, 0x59, 0x12, 0x34, 0x56];
        assert_eq!(parse("a8:a1:59:12:34:56"), Some(card));
        assert_eq!(parse("A8-A1-59-12-34-56"), Some(card));
        for wrong in ["", "a8:a1:59:12:34", "a8:a1:59:12:34:56:78", "a8:a1:59:12:34:5g", "a8a1:59:12:34:56:7"]
        {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_packet_says_the_address_sixteen_times() {
        let card = [1, 2, 3, 4, 5, 6];
        let packet = packet(card);
        assert_eq!(packet[..6], [0xff; 6]);
        assert!(packet[6..].chunks(6).all(|it| it == card));
        assert_eq!(packet[6..].len(), 16 * 6);
    }
}
