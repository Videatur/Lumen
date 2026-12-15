//! Which emoji the system's emoji font can draw (`IDWriteFont::HasCharacter`
//! on Segoe UI Emoji), so the emoji grid leaves out the ones newer than
//! the Windows installed.

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory, IDWriteFont,
};
use windows::core::BOOL;
use windows::core::w;

/// Segoe UI Emoji, as installed.
pub struct EmojiFont(IDWriteFont);

impl EmojiFont {
    /// Whether the font has a glyph for `c`.
    pub fn has(&self, c: char) -> bool {
        // SAFETY: `self.0` is a valid font; HasCharacter only reads it.
        unsafe { self.0.HasCharacter(u32::from(c)) }.is_ok_and(BOOL::as_bool)
    }
}

/// Segoe UI Emoji, or `None` when it cannot be found (every emoji is then
/// shown).
pub fn emoji_font() -> Option<EmojiFont> {
    let found = (|| -> windows::core::Result<Option<IDWriteFont>> {
        // SAFETY: plain DirectWrite calls with valid out-pointers; the
        // shared factory needs no COM initialization.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut collection = None;
            factory.GetSystemFontCollection(&raw mut collection, false)?;
            let Some(collection) = collection else {
                return Ok(None);
            };
            let mut index = 0;
            let mut exists = BOOL::default();
            collection.FindFamilyName(w!("Segoe UI Emoji"), &raw mut index, &raw mut exists)?;
            if !exists.as_bool() {
                return Ok(None);
            }
            let family = collection.GetFontFamily(index)?;
            family
                .GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
                .map(Some)
        }
    })();
    match found {
        Ok(font) => font.map(EmojiFont),
        Err(err) => {
            log::warn!("Segoe UI Emoji not opened: {err}");
            None
        }
    }
}
