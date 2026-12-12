//! User-supplied SHX companions live in the app's private font folder under their CAD style names.

use std::path::{Path, PathBuf};

use cadcraft_engine::fonts::shx;
use cadcraft_ui_egui::i18n::t;

pub(crate) fn is_font(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("shx"))
}

fn directory() -> Result<PathBuf, String> {
    super::settings_file().and_then(|p| p.parent().map(|dir| dir.join("Fonts"))).ok_or_else(|| t("Font folder unavailable.").into())
}

pub(crate) fn restore() {
    if let Ok(dir) = directory() {
        shx::set_font_dirs(vec![dir]);
    }
}

pub(crate) fn install(source: &Path) -> Result<String, String> {
    let dir = directory()?;
    let name = install_in(source, &dir)?;
    shx::set_font_dirs(vec![dir]);
    Ok(name)
}

fn install_in(source: &Path, dir: &Path) -> Result<String, String> {
    let name = source.file_name().and_then(|n| n.to_str()).filter(|_| is_font(source)).ok_or_else(|| t("Choose an SHX font file.").to_owned())?;
    let bytes = cadcraft_engine::capped_read::read_capped(source, 32 << 20).map_err(|e| e.to_string())?;
    let font = shx::ShxFont::parse(&bytes).map_err(|e| e.to_string())?;
    if !font.is_font() {
        return Err(t("This SHX contains shapes instead of a text font.").into());
    }
    // Reimporting a font deliberately updates it. The directory is app-private and the
    // atomic write leaves the previous font usable if the replacement fails.
    cadcraft_engine::atomic_write::write_atomic_making_folders(&dir.join(name.to_lowercase()), &bytes).map_err(|e| e.to_string())?;
    Ok(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_font_keeps_its_style_name_and_a_bad_reimport_preserves_it() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("cadview-shx-{}", std::process::id()));
        let library = root.join("Fonts");
        std::fs::create_dir_all(&root)?;
        let source = root.join("TestGlyph.SHX");
        // An original four-unit stroke made for this test.
        let bytes = shx::compile("*0,4,TestGlyph\n4,1,0,0\n*65,3,A\n1,044,0\n")?;
        std::fs::write(&source, &bytes)?;
        install_in(&source, &library)?;
        shx::set_font_dirs(vec![library.clone()]);
        assert!(shx::find("TESTGLYPH.shx").is_some_and(|font| font.has_shape(65)));
        std::fs::write(&source, b"invalid font")?;
        assert!(install_in(&source, &library).is_err());
        assert_eq!(std::fs::read(library.join("testglyph.shx"))?, bytes);
        shx::set_font_dirs(Vec::new());
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
