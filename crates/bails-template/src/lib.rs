//! The reader of Bails' HTML templates (#2): a small, strict HTML parser ([`html`]), the reading of a template's
//! `bails:id`s, `<bails:message>`s and `bails:message-…` attributes (#242), layout, heads, fragments and enclosures
//! ([`template`]), and the merging of a template with the layouts it extends ([`layouts`], #36), and the paths and
//! content types of assets' files ([`assets`], #255).
//!
//! `bails-macros` reads templates with it when a crate compiles, and `bails` reads them again with it in development,
//! when a template's file changed (#255), so both read a template the same way. It is a part of Bails, not an interface
//! of its own: use `bails`, whose `#[template]` reads the templates.

pub mod assets;
pub mod html;
pub mod layouts;
pub mod template;

/// The hash of a template file's content, FNV-1a of 64 bits: the macro records it for each file it reads, and
/// development mode compares it with the file's content to tell whether the file changed since (#255).
pub fn content_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_content_hash_is_fnv_1a() {
        assert_eq!(super::content_hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(super::content_hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(super::content_hash(b"<p>a</p>"), super::content_hash(b"<p>b</p>"));
    }
}
