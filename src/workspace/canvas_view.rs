//! The canvas viewer as the browser tab shows it: a page the app makes for a
//! canvas folder, in Chat's own colours and fonts, and the board it lays out
//! from `canvas.json` (served at `?board`).
use crate::canvas::{self, Canvas, Platform};
use crate::theme::Palette;
use std::path::Path;

const PAGE: &str = include_str!("../canvas/viewer.html");
const SCRIPT: &str = include_str!("../canvas/viewer.js");

/// Chat's look as CSS variables, for pages the app draws itself.
pub(super) fn theme_css(p: &Palette, ui_font: &str, mono: &str, ui_size: f32) -> String {
    let colors = [
        ("background", p.background),
        ("chrome", p.chrome),
        ("panel", p.panel),
        ("border", p.border),
        ("text", p.text),
        ("muted", p.muted),
        ("quiet", p.quiet),
        ("blue", p.blue),
        ("green", p.green),
        ("amber", p.amber),
        ("red", p.red),
        ("hover", p.hover),
        ("selected", p.selected),
        ("popover", p.popover),
        ("popover-border", p.popover_border),
        ("popover-hover", p.popover_hover),
    ];
    let mut css = String::from(":root {\n");
    css.push_str(&format!("  color-scheme: {};\n", if p.dark { "dark" } else { "light" }));
    for (name, color) in colors {
        css.push_str(&format!("  --{name}: #{color:06x};\n"));
    }
    let quote = |font: &str| format!("\"{}\"", font.replace('"', ""));
    css.push_str(&format!("  --ui-font: {};\n  --mono-font: {};\n  --ui-size: {ui_size}px;\n}}\n", quote(ui_font), quote(mono)));
    css
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The viewer page for the canvas in `dir`.
pub(super) fn page(dir: &Path, theme: &str) -> String {
    let title = canvas::load(dir).map(|c| c.name).unwrap_or_else(|_| "Canvas".into());
    PAGE.replace("{{TITLE}}", &escape_html(&title)).replace("{{THEME}}", theme).replace("{{SCRIPT}}", SCRIPT)
}

#[derive(serde::Serialize)]
struct FrameOut {
    id: &'static str,
    name: &'static str,
    width: f64,
    height: f64,
}

#[derive(serde::Serialize)]
struct ArtboardOut {
    id: String,
    name: String,
    file: String,
    url: String,
    exists: bool,
    frame: FrameOut,
    /// Whether it has a frame of its own rather than the canvas's.
    own_frame: bool,
    x: f64,
    y: f64,
}

#[derive(serde::Serialize)]
struct Board {
    name: String,
    platform: Platform,
    /// The frame screens use unless they have their own, and the platform's frames to pick from.
    frame: String,
    frames: Vec<FrameOut>,
    start: Option<String>,
    artboards: Vec<ArtboardOut>,
    problems: Vec<String>,
}

/// The board as the viewer draws it: every artboard placed, at its frame's
/// size, with its page's URL, and what's wrong with the canvas.
pub(super) fn board(dir: &Path) -> String {
    let board = match canvas::load(dir) {
        Ok(c) => lay_out(&c, dir),
        Err(why) => Board {
            name: "Canvas".into(),
            platform: Platform::Mobile,
            frame: Platform::Mobile.default_frame().id.into(),
            frames: frames(Platform::Mobile),
            start: None,
            artboards: Vec::new(),
            problems: vec![why],
        },
    };
    serde_json::to_string(&board).unwrap_or_default()
}

fn frames(platform: Platform) -> Vec<FrameOut> {
    platform.frames().iter().map(|f| FrameOut { id: f.id, name: f.name, width: f.width, height: f.height }).collect()
}

fn lay_out(c: &Canvas, dir: &Path) -> Board {
    let artboards = c
        .placed()
        .into_iter()
        .map(|p| {
            let path = canvas::inside(dir, &p.artboard.file);
            ArtboardOut {
                id: p.artboard.id.clone(),
                name: p.artboard.name.clone(),
                file: p.artboard.file.clone(),
                url: path.as_deref().map(super::served::local_url).unwrap_or_default(),
                exists: path.is_some_and(|p| p.is_file()),
                frame: FrameOut { id: p.frame.id, name: p.frame.name, width: p.frame.width, height: p.frame.height },
                own_frame: p.artboard.frame.as_deref().is_some_and(|f| c.platform.frame(f).is_some() && f != c.frame),
                x: p.x,
                y: p.y,
            }
        })
        .collect();
    let frame = c.platform.frame(&c.frame).unwrap_or_else(|| c.platform.default_frame()).id.to_string();
    Board { name: c.name.clone(), platform: c.platform, frame, frames: frames(c.platform), start: c.start.clone(), artboards, problems: c.problems(dir) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Artboard;

    #[test]
    fn themes_pages_like_chat() {
        let css = theme_css(&crate::theme::Palette::for_tests(true), "Inter", "SF \"Mono\"", 13.);
        assert!(css.contains("color-scheme: dark;"));
        assert!(css.contains("--background: #"));
        assert!(css.contains("--ui-font: \"Inter\";") && css.contains("--mono-font: \"SF Mono\";"));
        assert!(css.contains("--ui-size: 13px;"));
    }

    #[test]
    fn lays_out_the_board() {
        let root = std::env::temp_dir().join(format!("chat-canvas-view-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = canvas::create(&root, "Recipe <app>", Platform::Mobile).unwrap();
        std::fs::write(dir.join("screens/home.html"), "<p>home</p>").unwrap();
        let mut c = canvas::load(&dir).unwrap();
        c.artboards = vec![
            Artboard { id: "home".into(), name: "Home".into(), file: "screens/home.html".into(), frame: None, x: None, y: None, place: Default::default() },
            Artboard { id: "recipe".into(), name: "Recipe".into(), file: "screens/recipe.html".into(), frame: Some("iphone-se".into()), x: None, y: None, place: Default::default() },
        ];
        c.start = Some("home".into());
        canvas::save(&dir, &c).unwrap();

        let board: serde_json::Value = serde_json::from_str(&board(&dir)).unwrap();
        assert_eq!(board["name"], "Recipe <app>");
        assert_eq!(board["start"], "home");
        assert_eq!(board["artboards"][0]["exists"], true);
        assert_eq!(board["artboards"][0]["url"], super::super::served::local_url(&dir.join("screens/home.html")));
        assert_eq!(board["artboards"][1]["exists"], false);
        assert_eq!(board["artboards"][1]["frame"]["id"], "iphone-se");
        assert_eq!((board["artboards"][0]["own_frame"].clone(), board["artboards"][1]["own_frame"].clone()), (false.into(), true.into()));
        assert_eq!(board["frame"], "iphone-16");
        assert_eq!(board["frames"].as_array().unwrap().len(), Platform::Mobile.frames().len());
        assert_eq!(board["artboards"][1]["x"], 393. + 120.);
        assert_eq!(board["problems"].as_array().unwrap().len(), 1, "{board}");

        let page = page(&dir, ":root{}");
        assert!(page.contains("<title>Recipe &lt;app&gt;</title>"));
        assert!(page.contains("window.__canvas") && !page.contains("{{"));
        // A canvas that can't be read still gets a board, saying why.
        std::fs::write(dir.join("canvas.json"), "{").unwrap();
        let broken: serde_json::Value = serde_json::from_str(&super::board(&dir)).unwrap();
        assert!(broken["problems"][0].as_str().unwrap().contains("isn't a canvas"));
        let _ = std::fs::remove_dir_all(root);
    }
}
