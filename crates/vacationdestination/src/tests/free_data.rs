//! Games on the free data (`docs/free-data.md`), without `HOLIDAY.EXE`.
//!
//! `VACATIONDESTINATION_FREE_DATA=free-data-1.zip cargo test -p vacationdestination
//! free_data -- --ignored`: ignored otherwise, as the free data's texts
//! replace `lang/`'s for the whole process.

use super::*;

/// The normal game and the twelve scenarios in both languages start, run
/// for a while and draw; with `HOLIDAY_PNG` set, their screens go there.
#[test]
#[ignore = "needs the free data's zip, in a process of its own"]
fn free_data_plays() {
    let zip = PathBuf::from(std::env::var_os("VACATIONDESTINATION_FREE_DATA").expect("the zip"));
    let data = platform::free::FreeData::open_file(&zip).unwrap();
    std::thread::scope(|s| {
        for language in lang::Language::ALL {
            let dir = PathBuf::from("/free-data-test").join(language.code());
            crate::free::mount(&dir, &data, lang::Setting::Is(language));
            for scenario in 0..=13 {
                // (7 is the tutorial, which is a saved game)
                if scenario == 7 {
                    continue;
                }
                let dir = dir.clone();
                s.spawn(move || plays(&dir, language, scenario));
            }
        }
    });
}

fn plays(dir: &Path, language: lang::Language, scenario: u8) {
    assert!(read_opt(dir, "HOLIDAY.EXE").is_none());
    assert!(upgrade::present(dir));
    assert_eq!(lang::Setting::Auto.language(folder_land(dir)), language);
    let sound = Sound::new(dir, setup::Sound::Hi, platform::audio::Audio::silent()).shared();
    let saves = Saves {
        dir: PathBuf::from("/nonexistent"),
        game_maps: dir.join("MAPS"),
    };
    let config = Config::default();
    let mut h = VacationDestination::new(dir.to_path_buf(), saves, sound, config);
    h.resize(800, 600);
    h.intro_step(Duration::ZERO, MENU_AT);
    let name = |what: &str| format!("free-{}-{scenario}-{what}", language.code());
    if scenario == 0 {
        h.repaint();
        write_png(&h, &name("menu"));
    }
    h.start.hide();
    let settings = Settings {
        scenario,
        ..Settings::default()
    };
    let high = forms::high_scores(dir, Path::new("/nonexistent/HIGHSCOR.WAV"));
    let options = Options::default();
    let mut game = start_game_seeded(
        dir,
        &h.exe,
        &settings,
        scenario != 0,
        options,
        high,
        &h.sound,
        h.size,
        &config,
        1,
    );
    assert_eq!(game.world.scenario, scenario);
    game.world.clock.paused = false;
    for _ in 0..1500 {
        let _ = game.update(Duration::from_millis(u64::from(TICK_MS)));
    }
    h.game = Some(game);
    h.set_picture(Picture::Background);
    h.repaint();
    write_png(&h, &name("game"));
    // Drawn, not one colour: the island's many.
    let mut used = [false; 256];
    h.screen.pixels.iter().for_each(|&p| used[usize::from(p)] = true);
    assert!(used.iter().filter(|&&u| u).count() > 40, "{}", name("game"));
}
