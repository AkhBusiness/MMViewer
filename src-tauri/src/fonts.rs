//! The fonts that are on this PC, for the subtitles.
use windows::Win32::{
    Foundation::LPARAM,
    Graphics::Gdi::{CreateCompatibleDC, DeleteDC, EnumFontFamiliesExW, DEFAULT_CHARSET, LOGFONTW, TEXTMETRICW},
};

/// Windows calls this once for every font, and more than once for fonts with several kinds of letters.
unsafe extern "system" fn each(font: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, names: LPARAM) -> i32 {
    // SAFETY: `names` is the address given in `all`, and `font` is Windows' own description of a font.
    let names = &mut *(names.0 as *mut Vec<String>);
    let letters = &(*font).lfFaceName;
    let name = String::from_utf16_lossy(&letters[..letters.iter().position(|letter| *letter == 0).unwrap_or(letters.len())]);
    // Names that begin with @ are the same fonts turned on their side, for writing downwards.
    if !name.is_empty() && !name.starts_with('@') {
        names.push(name);
    }
    1
}

/// Their names, in the order of the alphabet.
pub fn all() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    // SAFETY: the list outlives the call, and what is made is freed again.
    unsafe {
        let screen = CreateCompatibleDC(None);
        let every = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
        EnumFontFamiliesExW(screen, &every, Some(each), LPARAM(&raw mut names as isize), 0);
        let _ = DeleteDC(screen);
    }
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_fonts_of_windows() {
        let fonts = super::all();
        assert!(fonts.iter().any(|font| font == "Segoe UI") && fonts.iter().any(|font| font == "Arial"));
        assert!(fonts.iter().all(|font| !font.starts_with('@')));
        assert!(fonts.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
