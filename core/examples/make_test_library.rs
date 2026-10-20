//! Writes a small tagged music library for trying the players out.
//!
//! cargo run -p music-core --example make_test_library --features test-util -- <dir>

use std::fs;
use std::path::PathBuf;

use lofty::picture::PictureType;
use music_core::testutil::{TestTags, solid_png, tag, write_wav};

struct Album {
    folder: &'static str,
    name: &'static str,
    artist: &'static str,
    titles: &'static [&'static str],
}

const ALBUMS: &[Album] = &[
    Album {
        folder: "Night Drive",
        name: "Night Drive",
        artist: "The Night Shift",
        titles: &["Midnight Run", "Neon Rain", "Tail Lights", "Last Exit"],
    },
    Album {
        folder: "Field Notes",
        name: "Field Notes",
        artist: "Ada Lin",
        titles: &["Morning Field", "Paper Birds", "Low Tide", "Quiet Hours"],
    },
    Album {
        folder: "노을",
        name: "노을",
        artist: "하늘",
        titles: &["저녁 노을", "바람의 노래", "사랑해"],
    },
];

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("usage: make_test_library <dir>"));
    let embedded_cover = solid_png(256, [64, 96, 200]);

    for (a, album) in ALBUMS.iter().enumerate() {
        for (i, &title) in album.titles.iter().enumerate() {
            let path = dir.join(album.folder).join(format!("{:02} {title}.wav", i + 1));
            write_wav(&path, 6.0, 220.0 + 110.0 * (a * 4 + i) as f32);
            let pictures = if a == 0 {
                vec![(PictureType::CoverFront, embedded_cover.clone())]
            } else {
                Vec::new()
            };
            tag(
                &path,
                &TestTags {
                    title: Some(title),
                    artist: Some(album.artist),
                    album: Some(album.name),
                    track: Some(i as u32 + 1),
                    pictures,
                    ..Default::default()
                },
            );
        }
    }
    fs::write(dir.join("Field Notes/cover.png"), solid_png(256, [200, 120, 60])).unwrap();
    fs::write(dir.join("broken.mp3"), b"this is not audio").unwrap();

    println!("{}", dir.display());
}
