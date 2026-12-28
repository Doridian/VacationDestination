//! The port's own forms, for a game folder without `HOLIDAY.EXE` (the free
//! data's, `docs/free-data.md`), whose DFMs the port reads otherwise. The
//! game sizes and places its forms and their images itself, so only what
//! it takes from the DFMs is here: each form's images, which it fills by
//! their names, in the order they're drawn in; the background; and where
//! the three forms are that it doesn't place before they're first shown.

use vcl::Rect;
use vcl::color::Color;
use vcl::form::{Component, Form, Kind};

#[derive(Clone, Copy)]
struct Layout {
    class: &'static str,
    color: Color,
    /// Where the form is until the game places it.
    at: (i32, i32),
    images: &'static [&'static str],
}

const fn layout(class: &'static str, images: &'static [&'static str]) -> Layout {
    Layout {
        class,
        color: Color::BTN_FACE,
        at: (0, 0),
        images,
    }
}

const fn at(left: i32, top: i32, of: Layout) -> Layout {
    Layout { at: (left, top), ..of }
}

const fn black(of: Layout) -> Layout {
    Layout {
        color: Color::BLACK,
        ..of
    }
}

const LAYOUTS: [Layout; 21] = [
    black(layout("THINTERGRUND", &["backgroundimage"])),
    layout("TBAUMENUE", &["Baumenuebild"]),
    layout(
        "THAUPTSCHIRM",
        &[
            "NSScrollbild",
            "Kleinbild",
            "CloseBild",
            "Hauptbild",
            "Ueberschriftbild",
            "ButtonImage",
            "WOScrollbild",
            "InfoImage",
            "Statusimage",
            "eckimage",
        ],
    ),
    layout("TAUKTIONSFORM", &["AuktionsImage", "leiste", "knopfimage"]),
    layout("TSABOWIN", &["Saboimage"]),
    layout("TINFOBOX2", &["Infoimage"]),
    at(305, 139, layout("TDATEIMENUE", &["Dateimenuebild"])),
    at(200, 96, layout("TENDEFORM", &["EndeImage"])),
    layout("TKOMPASSFORM", &["Bild"]),
    layout("TFERNSEHER", &["tvimage", "tvleiimage"]),
    // (its client area is covered by its image)
    layout("TSTARTFORM", &["Bild"]),
    layout("TLADENFORM", &["Bild"]),
    layout("TOPTIONENFORM", &["bild"]),
    layout("THIGHSCOREFORM", &["bild"]),
    at(223, 74, black(layout("TSCHLUSSFORM", &["Bild", "Image1"]))),
    layout("TGELDMENUFORM", &["UeberschriftImage", "BildImage", "MenuImage"]),
    layout("TUMENUFORM", &["bild"]),
    layout("TCREDITFORM", &["Bild"]),
    layout("TPAUSEFORM", &["Pausebild"]),
    layout(
        "TUEBERSICHTSMAP2",
        &[
            "Ueberschriftbild",
            "Umschaltbild",
            "NSScrollbild",
            "Menubild",
            "MapBild",
        ],
    ),
    layout("THELPFORM", &["Bild"]),
];

/// The form of `class` (upper case, as the EXE's resources are named).
pub fn form(class: &str) -> Option<Form> {
    let l = LAYOUTS.iter().find(|l| l.class == class)?;
    let component = |name: &str, class: &str, kind, bounds, visible, parent| Component {
        name: name.as_bytes().to_vec(),
        class: class.as_bytes().to_vec(),
        kind,
        bounds,
        visible,
        enabled: true,
        tag: 0,
        events: Vec::new(),
        parent,
    };
    let kind = Kind::Form {
        color: l.color,
        stay_on_top: false,
        maximized: false,
    };
    let bounds = Rect::new(l.at.0, l.at.1, 0, 0);
    let mut components = vec![component("", class, kind, bounds, false, None)];
    components.extend(l.images.iter().map(|name| {
        let kind = Kind::Image { picture: None };
        component(name, "TImage", kind, Rect::default(), true, Some(0))
    }));
    Some(Form { components })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The port's own forms have the images of `HOLIDAY.EXE`'s, in their
    /// order, and the three positions. Skipped without `orig/`.
    #[test]
    fn like_the_originals() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../orig");
        let Some(exe) = crate::read_opt(&dir, "HOLIDAY.EXE") else {
            eprintln!("skipping: no {}", dir.join("HOLIDAY.EXE").display());
            return;
        };
        for l in &LAYOUTS {
            let (own, theirs) = (form(l.class).unwrap(), crate::load_form(&exe, l.class));
            let images = |f: &Form| -> Vec<Vec<u8>> {
                f.components
                    .iter()
                    .filter(|c| matches!(c.kind, Kind::Image { .. }))
                    .map(|c| c.name.clone())
                    .collect()
            };
            assert_eq!(images(&own), images(&theirs), "{}", l.class);
            if l.at != (0, 0) {
                let at = |f: &Form| (f.form().bounds.left, f.form().bounds.top);
                assert_eq!(at(&own), at(&theirs), "{}", l.class);
            }
        }
    }
}
