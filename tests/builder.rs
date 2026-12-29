//! The CLI calls the same builder as the installable module.
use anyhow::Result;
use kumite_pak::Pak;
use ok_ehrgeiz_pak_builder::{Ehrgeiz, GAME, files};
use ok_pak_common::{
    builder::{Files, InputKind, PakBuilder, Source, Sources},
    cli::build_file,
};
use std::{
    fs::{self, File},
    io::BufReader,
    path::Path,
    sync::atomic::AtomicU64,
};

fn build(game: &str, disc: Option<&Path>, out: &Path, stop: bool, music: bool) -> Result<()> {
    let mut from = Sources::new();
    if let Some(image) = disc {
        let skip = if music { vec![] } else { vec!["music".into()] };
        from.insert("ehrgeiz".into(), Source { files: Files::at(image, InputKind::Image)?, skip });
    }
    build_file(&Ehrgeiz, game, &from, out, &|_| {}, &|| stop, &AtomicU64::default())
}

#[test]
fn one_disc_and_a_playable_module() {
    let [game] = Ehrgeiz.games() else { panic!("one game") };
    let [disc] = game.inputs else { panic!("one input") };
    assert_eq!((game.id, disc.id, disc.required, disc.kind), ("ehrgeiz", "ehrgeiz", true, InputKind::Image));
    assert_eq!(game.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(game.data, 3);
    assert_eq!(disc.optional.iter().map(|p| p.id).collect::<Vec<_>>(), ["music"]);
    let wasm = Ehrgeiz.logic();
    assert!(wasm.starts_with(b"\0asm"));
    for name in ["kumite_api", "kumite_start", "kumite_tick", "kumite_draw"] {
        assert!(wasm.windows(name.len()).any(|w| w == name.as_bytes()));
    }
}

#[test]
fn failed_build_preserves_the_old_pak() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("game.pak");
    let image = dir.path().join("one.cue");
    fs::write(&out, b"previous pak")?;
    fs::write(dir.path().join("disk.bin"), [0; 2352 * 20])?;
    fs::write(&image, "FILE \"disk.bin\" BINARY\n TRACK 01 MODE2/2352\n INDEX 01 00:00:00\n")?;
    for (id, disc, stop, why) in [
        ("other", None, false, "no game"),
        (GAME.id, None, false, "disc is missing"),
        (GAME.id, Some(image.as_path()), true, "cancelled"),
        (GAME.id, Some(image.as_path()), false, "ISO 9660"),
    ] {
        let err = build(id, disc, &out, stop, true).unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
        assert_eq!(fs::read(&out)?, b"previous pak");
        assert!(!out.with_extension("part").exists() && !out.with_extension("work").exists());
    }
    Ok(())
}

fn verify(file: &Path, music: bool) -> Result<()> {
    let mut pak = Pak::open(BufReader::new(File::open(file)?))?;
    pak.verify()?;
    let m = pak.manifest();
    assert_eq!(m.id, GAME.id);
    assert_eq!(m.version, GAME.version);
    assert_eq!(m.data, GAME.data);
    assert_eq!(pak.logic()?, Ehrgeiz.logic());
    let mut expected = vec!["logic.wasm".to_owned(), "manifest.json".into()];
    for path in files(music) {
        let magic: &[u8] = match path.rsplit('.').next().unwrap() {
            "glb" => b"glTF",
            "png" => b"\x89PNG",
            "wav" => b"RIFF",
            // A fighter's action table begins its moves, and a clip's name its motions.
            "txt" => b"a ",
            "bin" => b"",
            _ => b"fLaC",
        };
        let file = format!("assets/{path}");
        assert!(pak.read_part(&file, 0, 4)?.starts_with(magic), "{file}");
        expected.push(file);
    }
    expected.sort();
    let mut names = pak.names()?;
    names.sort();
    assert_eq!(names, expected);
    Ok(())
}

#[test]
fn full_disc_and_without_music() -> Result<()> {
    let Some(disc) = std::env::var_os("EHRGEIZ_DISC") else { return Ok(()) };
    let dir = tempfile::tempdir()?;
    let out = dir.path().join("game.pak");
    for music in [true, false] {
        build(GAME.id, Some(Path::new(&disc)), &out, false, music)?;
        verify(&out, music)?;
    }
    Ok(())
}

#[test]
fn openkumite_can_draw_the_game() -> Result<()> {
    let (Some(engine), Some(pak)) = (std::env::var_os("OPENKUMITE"), std::env::var_os("OK_EHRGEIZ_PAK")) else {
        return Ok(());
    };
    let dir = tempfile::tempdir()?;
    let render = |ticks: &str, pads: &str| -> Result<Vec<u8>> {
        let path = dir.path().join(format!("{ticks}.png"));
        let result = std::process::Command::new(&engine)
            .arg(&pak)
            .args(["--size", "960x540", "--frames", ticks, "--pads", pads, "--shot"])
            .arg(&path)
            .env("OPENKUMITE_SAVE_DIR", dir.path())
            .output()?;
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let bytes = fs::read(path)?;
        assert!(bytes.starts_with(b"\x89PNG") && bytes.len() > 10000);
        Ok(bytes)
    };
    let title = render("30", "0")?;
    let battle = render("900", "0,1,0,1,0,1,0,0")?;
    let pause = render("960", "0,1,0,1,0,1,0,0,0,0,0,0,0,0,256,0")?;
    assert!(title != battle && battle != pause);
    Ok(())
}
