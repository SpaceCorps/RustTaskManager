//! Apple's icon files, which hold one icon in many sizes.

/// Sizes that hold a PNG, from the best to the worst for a list.
const KINDS: [&[u8; 4]; 7] = [
    b"ic12", b"icp6", b"ic07", b"ic11", b"ic13", b"ic08", b"ic09",
];
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The best PNG in the file.
pub fn png(file: &[u8]) -> Option<&[u8]> {
    let mut rest = file.strip_prefix(b"icns")?.get(4..)?;
    let mut best: Option<(usize, &[u8])> = None;
    while let Some((head, _)) = rest.split_at_checked(8) {
        let (kind, length) = head.split_at(4);
        let length = u32::from_be_bytes(length.try_into().ok()?) as usize;
        // The length counts the head, too.
        let Some(data) = rest.get(8..length) else {
            break;
        };
        if data.starts_with(PNG)
            && let Some(rank) = KINDS.iter().position(|known| *known == kind)
            && best.is_none_or(|(old, _)| rank < old)
        {
            best = Some((rank, data));
        }
        rest = &rest[length..];
    }
    best.map(|(_, data)| data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let length = (data.len() as u32 + 8).to_be_bytes();
        [kind, &length[..], data].concat()
    }

    #[test]
    fn finds_the_best_png() {
        let small = [PNG, b"small"].concat();
        let large = [PNG, b"large"].concat();
        let body = [
            entry(b"TOC ", b"1234"),
            entry(b"ic09", &large),
            entry(b"ic12", &small),
            entry(b"ic07", b"not a png"),
        ]
        .concat();
        let file = entry(b"icns", &body);
        assert_eq!(png(&file), Some(&small[..]));
        // A file that was cut off still gives what is whole.
        assert_eq!(png(&file[..file.len() - 20]), Some(&large[..]));
    }

    #[test]
    fn rejects_other_files() {
        assert_eq!(png(b""), None);
        assert_eq!(png(b"icns"), None);
        assert_eq!(png(b"icns\0\0\0\x10ic12\0\0\0\0"), None);
        assert_eq!(png(b"nope\0\0\0\x08"), None);
    }
}
