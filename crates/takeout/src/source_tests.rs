use super::*;
use crate::testing::*;
use std::{os::unix::fs::symlink, time::SystemTime};

const PART: &str = "takeout-20260101T000000Z-1-";

fn open(selection: Selection) -> Result<Source, Interruption> {
    Source::open(selection, Limits::default())
}

fn error(selection: Selection) -> Interruption {
    open(selection).err().expect("selection must be rejected")
}

/// Paths with the issues or attachment each position reports.
fn summary(source: &Source) -> Vec<(String, String)> {
    source
        .work
        .iter()
        .map(|work| {
            let state = match &work.item {
                Item::Media {
                    sidecar, issues, ..
                } => {
                    let issues: Vec<_> = issues.iter().map(|issue| issue.code()).collect();
                    format!(
                        "media {} {}",
                        if sidecar.is_some() { "paired" } else { "alone" },
                        issues.join(",")
                    )
                    .trim()
                    .to_owned()
                }
                Item::Rejected(issue) => format!("rejected {}", issue.code()),
                Item::Notice(issue) => format!("notice {}", issue.code()),
            };
            (
                work.path.rsplit('/').next().unwrap_or_default().to_owned(),
                state,
            )
        })
        .collect()
}

fn states(source: &Source) -> Vec<String> {
    summary(source)
        .into_iter()
        .map(|(_, state)| state)
        .collect()
}

fn copied(source: &mut Source, position: usize) -> Result<Vec<u8>, CopyError> {
    let mut bytes = vec![];
    source.copy_media(position, &mut bytes).map(|()| bytes)
}

fn sample() -> Files {
    let mut files = vec![];
    pair(
        &mut files,
        &format!("{KOREAN}/2026년의 사진"),
        "a.jpg",
        jpeg(1),
    );
    pair(&mut files, &format!("{KOREAN}/여행"), "b.jpg", jpeg(2));
    file(&mut files, format!("{KOREAN}/여행/c.jpg"), jpeg(3));
    file(
        &mut files,
        format!("{KOREAN}/여행/메타데이터.json"),
        br#"{"title":"Trip"}"#.to_vec(),
    );
    files
}

fn write_parts(
    directory: &Path,
    extension: &str,
    files: &Files,
    split: usize,
    write: fn(&Path, &Files),
) -> Vec<PathBuf> {
    files
        .chunks(split)
        .enumerate()
        .map(|(index, files)| {
            let path = directory.join(format!("{PART}{:03}.{extension}", index + 1));
            write(&path, &files.to_vec());
            path
        })
        .collect()
}

#[test]
fn reads_equivalent_folders_and_split_archives() {
    let directory = TempDirectory::new();
    let files = sample();
    write_folder(&directory.0, &files);
    let mut folder = open(Selection::Folder(directory.0.clone())).unwrap();
    let mut expected = summary(&folder);
    assert_eq!(
        expected,
        [
            ("a.jpg".into(), "media paired".into()),
            ("b.jpg".into(), "media paired".into()),
            ("c.jpg".into(), "media alone sidecar_missing".into()),
        ]
    );
    assert_eq!(copied(&mut folder, 1).unwrap(), jpeg(2));
    folder.verify_unchanged().unwrap();
    // Choosing the Takeout directory itself gives the same identity.
    let inner = open(Selection::Folder(directory.0.join("Takeout"))).unwrap();
    assert_eq!(inner.fingerprint, folder.fingerprint);

    for (extension, write) in [("zip", write_zip as fn(&Path, &Files)), ("tgz", write_tgz)] {
        // Each part holds one file, so every sidecar is in another part.
        let parts = write_parts(&directory.0, extension, &files, 1, write);
        let mut source = open(Selection::Archives(parts.clone())).unwrap();
        let mut found = summary(&source);
        found.sort();
        expected.sort();
        assert_eq!(found, expected);
        for position in 0..source.work.len() {
            let name = source.work[position].path.clone();
            let original = files.iter().find(|(path, _)| *path == name).unwrap();
            assert_eq!(copied(&mut source, position).unwrap(), original.1);
        }
        source.verify_unchanged().unwrap();

        let moved = TempDirectory::new();
        let mut reordered: Vec<_> = parts
            .iter()
            .map(|part| {
                let target = moved.0.join(part.file_name().unwrap());
                fs::rename(part, &target).unwrap();
                target
            })
            .collect();
        assert_eq!(
            source.verify_unchanged(),
            Err(Interruption::SourceUnavailable)
        );
        reordered.reverse();
        let again = open(Selection::Archives(reordered)).unwrap();
        assert_eq!(again.fingerprint, source.fingerprint);
        assert_eq!(
            again.work.iter().map(|w| &w.locator).collect::<Vec<_>>(),
            source.work.iter().map(|w| &w.locator).collect::<Vec<_>>()
        );
    }
}

#[test]
fn rejects_selections_that_are_not_one_export() {
    let directory = TempDirectory::new();
    let files = sample();
    let parts = write_parts(&directory.0, "tgz", &files, 1, write_tgz);
    let archives = |parts: &[&PathBuf]| {
        Selection::Archives(parts.iter().map(|part| (*part).clone()).collect())
    };
    assert_eq!(
        error(archives(&[&parts[0], &parts[2]])),
        Interruption::MissingPart
    );
    let copy = directory.0.join("renamed.tgz");
    fs::copy(&parts[0], &copy).unwrap();
    // Equal parts under unrelated names keep separate locators.
    let repeated = open(archives(&[&parts[0], &copy])).unwrap();
    assert_eq!(
        states(&repeated),
        ["media alone duplicate_path", "media alone duplicate_path"]
    );
    assert_ne!(repeated.work[0].locator, repeated.work[1].locator);
    assert_eq!(error(archives(&[&copy, &copy])), Interruption::RepeatedPart);
    let zip = directory.0.join("other.zip");
    write_zip(&zip, &files);
    assert_eq!(error(archives(&[&copy, &zip])), Interruption::MixedExport);
    fs::write(&copy, b"plain text").unwrap();
    assert_eq!(error(archives(&[&copy])), Interruption::UnsupportedSource);
    write_zip(&zip, &vec![("Takeout/Drive/a.jpg".into(), jpeg(1))]);
    assert_eq!(error(archives(&[&zip])), Interruption::UnsupportedSource);
    assert_eq!(
        error(Selection::Folder(directory.0.clone())),
        Interruption::UnsupportedSource
    );
    assert_eq!(
        error(Selection::Folder(directory.0.join("absent"))),
        Interruption::SourceUnavailable
    );
}

#[test]
fn only_a_stated_exporter_can_conflict() {
    let directory = TempDirectory::new();
    let mut files = sample();
    write_folder(&directory.0, &files);
    let account = Account::new("owner@example.com").unwrap();
    let folder = open(Selection::Folder(directory.0.clone())).unwrap();
    folder.check_exporter(&account).unwrap();
    file(
        &mut files,
        "Takeout/archive_browser.html".into(),
        b"<h1>Archive for Other@example.com</h1>".to_vec(),
    );
    write_folder(&directory.0, &files);
    let zip = directory.0.join("a.zip");
    write_zip(&zip, &files);
    for selection in [
        Selection::Folder(directory.0.clone()),
        Selection::Archives(vec![zip]),
    ] {
        let source = open(selection).unwrap();
        assert_eq!(
            source.check_exporter(&account),
            Err(Interruption::AccountConflict)
        );
        source
            .check_exporter(&Account::new("other@EXAMPLE.com").unwrap())
            .unwrap();
    }
}

#[test]
fn extracted_folder_account_metadata_is_found_and_matched_recursively() {
    let directory = TempDirectory::new();
    write_folder(&directory.0, &sample());
    let selection = Selection::Folder(directory.0.clone());
    let limits = Limits::default();
    let account = Account::new("Owner@example.com").unwrap();
    let nested = directory.0.join("Takeout/Google Photos/Album/account.yaml");
    fs::create_dir_all(nested.parent().unwrap()).unwrap();
    fs::write(
        &nested,
        "  account: \"owner@EXAMPLE.com\"  # export owner\n",
    )
    .unwrap();
    check_account_files(&selection, &account, &limits).unwrap();

    fs::write(&nested, "account: owner\n").unwrap();
    check_account_files(
        &selection,
        &Account::new("owner@gmail.com").unwrap(),
        &limits,
    )
    .unwrap();

    // The GUI accepts either a Gmail name or a full address. Matching strips
    // the Gmail suffix from both sides, regardless of how account.yaml writes it.
    let gui_account = Account::from_google_input("pastry.personal8").unwrap();
    fs::write(&nested, "account: pastry.personal8@gmail.com\n").unwrap();
    check_account_files(&selection, &gui_account, &limits).unwrap();

    let gui_account = Account::from_google_input("pastry.personal8@gmail.com").unwrap();
    fs::write(&nested, "account: pastry.personal8\n").unwrap();
    check_account_files(&selection, &gui_account, &limits).unwrap();

    let gui_account = Account::from_google_input("  pastry.personal8  ").unwrap();
    fs::write(&nested, "account: \" pastry.personal8@gmail.com \"\n").unwrap();
    check_account_files(&selection, &gui_account, &limits).unwrap();

    fs::write(&nested, "account: another.person@gmail.com\n").unwrap();
    let Err(AccountFileCheckError::Conflict(details)) = check_account_files_detailed(
        &selection,
        &Account::from_google_input("pastry.personal8").unwrap(),
        &limits,
    ) else {
        panic!("expected detailed account conflict");
    };
    assert_eq!(details.gui_input, "pastry.personal8");
    assert_eq!(details.account_yaml_input, "another.person@gmail.com");
    assert_eq!(details.gui_match, "pastry.personal8");
    assert_eq!(details.account_yaml_match, "another.person");

    fs::write(&nested, "account: someone-else@example.com\n").unwrap();
    assert_eq!(
        check_account_files(&selection, &account, &limits),
        Err(Interruption::AccountConflict)
    );

    // Match keys fold case, and a Gmail name never matches a non-Gmail
    // address that shares its local part.
    let gui_account = Account::from_google_input("Pastry.Personal8@GMAIL.COM").unwrap();
    fs::write(&nested, "account: pastry.personal8@gmail.com\n").unwrap();
    check_account_files(&selection, &gui_account, &limits).unwrap();

    fs::write(&nested, "account: owner@example.com\n").unwrap();
    check_account_files(
        &selection,
        &Account::from_google_input("owner@example.com").unwrap(),
        &limits,
    )
    .unwrap();
    assert_eq!(
        check_account_files(
            &selection,
            &Account::from_google_input("owner@gmail.com").unwrap(),
            &limits,
        ),
        Err(Interruption::AccountConflict)
    );
}

#[test]
fn extracted_folder_requires_a_readable_account_value() {
    let directory = TempDirectory::new();
    write_folder(&directory.0, &sample());
    let selection = Selection::Folder(directory.0.clone());
    let limits = Limits::default();
    let account = Account::new("owner@example.com").unwrap();
    assert_eq!(
        check_account_files(&selection, &account, &limits),
        Err(Interruption::AccountFileMissing)
    );
    let metadata = directory.0.join("Takeout/Google Photos/account.yaml");
    fs::create_dir_all(metadata.parent().unwrap()).unwrap();
    fs::write(metadata, "owner: owner@example.com\n").unwrap();
    assert_eq!(
        check_account_files(&selection, &account, &limits),
        Err(Interruption::AccountFileMissing)
    );
}

/// Replace bytes while keeping the path, size and modification time.
fn tamper(path: &Path, change: impl FnOnce(&mut Vec<u8>)) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    let mut bytes = fs::read(path).unwrap();
    let length = bytes.len();
    change(&mut bytes);
    assert_eq!(bytes.len(), length);
    let file = OpenOptions::new().write(true).open(path).unwrap();
    file.write_all_at(&bytes, 0).unwrap();
    file.set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
    assert_eq!(
        fs::metadata(path).unwrap().modified().unwrap(),
        modified as SystemTime
    );
}

#[test]
fn changed_bytes_never_pass_as_inventoried_media() {
    let directory = TempDirectory::new();
    let files = sample();
    write_folder(&directory.0, &files);
    let zip = directory.0.join("a.zip");
    let tgz = directory.0.join("a.tgz");
    write_zip(&zip, &files);
    write_tgz(&tgz, &files);
    let first = directory.0.join(&files[0].0);
    for (selection, path) in [
        (Selection::Folder(directory.0.clone()), &first),
        (Selection::Archives(vec![zip.clone()]), &zip),
        (Selection::Archives(vec![tgz.clone()]), &tgz),
    ] {
        let mut source = open(selection).unwrap();
        tamper(path, |bytes| {
            let middle = bytes.len() / 2;
            bytes[middle] ^= 1;
        });
        assert_eq!(
            copied(&mut source, 0),
            Err(CopyError::Source(Interruption::SourceChanged)),
            "{}",
            path.display()
        );
        assert!(matches!(
            source.verify_unchanged(),
            Err(Interruption::SourceChanged)
        ));
    }
}

#[test]
fn folders_never_follow_links_or_replaced_directories() {
    let directory = TempDirectory::new();
    let outside = TempDirectory::new();
    let files = sample();
    write_folder(&directory.0, &files);
    write_folder(&outside.0, &files);
    let album = directory.0.join(format!("{KOREAN}/여행"));
    symlink(outside.0.join(&files[0].0), album.join("link.jpg")).unwrap();
    symlink(&outside.0, album.join("linked")).unwrap();
    fs::write(album.join(".DS_Store"), b"finder").unwrap();
    let mut source = open(Selection::Folder(directory.0.clone())).unwrap();
    let found = summary(&source);
    for name in ["link.jpg", "linked"] {
        assert!(found.contains(&(name.into(), "notice unsafe_entry".into())));
    }
    assert_eq!(found.len(), 5);
    // The replacement holds the same bytes, so only the link gives it away.
    fs::rename(&album, directory.0.join("moved")).unwrap();
    symlink(outside.0.join(format!("{KOREAN}/여행")), &album).unwrap();
    assert_eq!(
        copied(&mut source, 1),
        Err(CopyError::Source(Interruption::SourceChanged))
    );
}

#[test]
fn unsafe_archive_entries_are_reported_and_later_media_continues() {
    let directory = TempDirectory::new();
    let mut builder = tar::Builder::new(vec![]);
    for name in [
        "../escape.jpg",
        "/absolute.jpg",
        "Takeout/Google Photos/../x.jpg",
        "Takeout//x.jpg",
    ] {
        let mut header = tar_header(3, tar::EntryType::Regular);
        header.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        builder.append(&header, &b"abc"[..]).unwrap();
    }
    for kind in [
        tar::EntryType::Symlink,
        tar::EntryType::Link,
        tar::EntryType::Fifo,
    ] {
        let mut header = tar_header(0, kind);
        builder
            .append_link(&mut header, format!("{ENGLISH}/l.jpg"), "/etc/passwd")
            .unwrap();
    }
    for _ in 0..2 {
        let mut header = tar_header(0, tar::EntryType::Directory);
        builder
            .append_data(&mut header, format!("{ENGLISH}/album/"), &b""[..])
            .unwrap();
    }
    // Long enough to need a GNU long name record.
    let long = format!("{ENGLISH}/{}/{}.jpg", "d".repeat(120), "n".repeat(120));
    let mut header = tar_header(jpeg(1).len(), tar::EntryType::Regular);
    builder
        .append_data(&mut header, &long, jpeg(1).as_slice())
        .unwrap();
    let tgz = directory.0.join("a.tgz");
    fs::write(&tgz, gzip(&builder.into_inner().unwrap())).unwrap();
    let mut source = open(Selection::Archives(vec![tgz])).unwrap();
    let mut expected = vec!["notice unsafe_entry"; 7];
    expected.push("media alone sidecar_missing");
    assert_eq!(states(&source), expected);
    assert_eq!(source.work[7].path, long);
    assert_eq!(copied(&mut source, 7).unwrap(), jpeg(1));
}

#[test]
fn entry_limits_skip_and_source_limits_stop() {
    let directory = TempDirectory::new();
    let mut files = vec![];
    pair(&mut files, ENGLISH, "big.jpg", vec![0; 5000]);
    pair(&mut files, ENGLISH, "small.jpg", jpeg(1));
    file(
        &mut files,
        format!("{ENGLISH}/wide.jpg.json"),
        vec![b' '; 3000],
    );
    file(&mut files, format!("{ENGLISH}/a/b/c/deep.jpg"), jpeg(2));
    write_folder(&directory.0, &files);
    let zip = directory.0.join("a.zip");
    let tgz = directory.0.join("a.tgz");
    write_zip(&zip, &files);
    write_tgz(&tgz, &files);
    let selections = [
        Selection::Folder(directory.0.clone()),
        Selection::Archives(vec![zip]),
        Selection::Archives(vec![tgz]),
    ];
    for selection in selections {
        let limits = Limits {
            media_bytes: 4000,
            sidecar_bytes: 2000,
            depth: 5,
            ..Limits::default()
        };
        let mut source = Source::open(selection.clone(), limits).unwrap();
        let mut found = states(&source);
        let position = source
            .work
            .iter()
            .position(|work| work.path.ends_with("small.jpg"))
            .unwrap();
        assert_eq!(copied(&mut source, position).unwrap(), jpeg(1));
        found.sort();
        assert_eq!(
            found,
            [
                "media paired",
                "notice sidecar_malformed",
                "notice unsafe_entry",
                "rejected media_too_large",
            ]
        );
        for limits in [
            Limits {
                expanded_bytes: 6000,
                ..Limits::default()
            },
            Limits {
                entries: 3,
                ..Limits::default()
            },
            Limits {
                inventory_bytes: 600,
                ..Limits::default()
            },
        ] {
            assert_eq!(
                Source::open(selection.clone(), limits).err(),
                Some(Interruption::LimitExceeded)
            );
        }
    }
}

#[test]
fn damage_skips_one_zip_entry_and_stops_a_tar_stream() {
    let directory = TempDirectory::new();
    let mut files = vec![];
    for (index, name) in ["a.jpg", "b.jpg"].iter().enumerate() {
        file(&mut files, format!("{ENGLISH}/{name}"), jpeg(index as u64));
    }
    let zip = directory.0.join("a.zip");
    write_zip(&zip, &files);
    tamper(&zip, |bytes| {
        let start = bytes
            .windows(5)
            .position(|window| window == b"a.jpg")
            .unwrap();
        bytes[start + 200] ^= 0xff;
    });
    let mut source = open(Selection::Archives(vec![zip])).unwrap();
    assert_eq!(
        states(&source),
        ["rejected damaged_entry", "media alone sidecar_missing"]
    );
    assert_eq!(copied(&mut source, 1).unwrap(), jpeg(1));

    let tgz = directory.0.join("a.tgz");
    write_tgz(&tgz, &files);
    let whole = fs::read(&tgz).unwrap();
    for damaged in [
        whole[..whole.len() / 2].to_vec(),
        // The entries are intact, but the trailing checksum is not.
        {
            let mut bytes = whole.clone();
            let last = bytes.len() - 6;
            bytes[last] ^= 1;
            bytes
        },
        {
            let mut tar = tar_bytes(&files);
            tar[10] ^= 1;
            gzip(&tar)
        },
    ] {
        fs::write(&tgz, damaged).unwrap();
        assert_eq!(
            error(Selection::Archives(vec![tgz.clone()])),
            Interruption::SourceDamaged
        );
    }
}

#[test]
fn trash_and_locked_folder_items_stay_out() {
    let directory = TempDirectory::new();
    let mut files = vec![];
    pair(&mut files, &format!("{KOREAN}/2026"), "kept.jpg", jpeg(1));
    for (folder, number) in [("휴지통", 2), ("잠긴 폴더", 3)] {
        pair(
            &mut files,
            &format!("{KOREAN}/{folder}"),
            "x.jpg",
            jpeg(number),
        );
    }
    // Another language is recognized from its sidecars, including for media
    // that has no sidecar of its own.
    let flagged = sidecar("y.jpg", 1, r#","trashed":true"#);
    file(&mut files, format!("{KOREAN}/Papierkorb/y.jpg"), jpeg(4));
    file(
        &mut files,
        format!("{KOREAN}/Papierkorb/y-edited.jpg"),
        jpeg(5),
    );
    file(
        &mut files,
        format!("{KOREAN}/Papierkorb/y.jpg.json"),
        flagged,
    );
    pair(&mut files, &format!("{KOREAN}/2026"), "also.jpg", jpeg(6));
    file(&mut files, format!("{KOREAN}/2026/locked.jpg"), jpeg(7));
    file(
        &mut files,
        format!("{KOREAN}/2026/locked.jpg.json"),
        sidecar("locked.jpg", 1, r#","inLockedFolder":true"#),
    );
    write_folder(&directory.0, &files);
    let zip = directory.0.join("a.zip");
    write_zip(&zip, &files);
    for selection in [
        Selection::Folder(directory.0.clone()),
        Selection::Archives(vec![zip]),
    ] {
        let source = open(selection).unwrap();
        let mut found = states(&source);
        found.sort();
        assert_eq!(
            found,
            [
                "media paired",
                "media paired",
                "notice locked_folder_skipped",
                "notice trash_skipped",
                "rejected locked_folder_skipped",
                "rejected trash_skipped",
                "rejected trash_skipped",
            ]
        );
    }
}

#[test]
fn decomposed_file_names_keep_their_sidecars() {
    let directory = TempDirectory::new();
    // HFS+ volumes return names like these, while the JSON title stays composed.
    let album = "Takeout/Google \u{1111}\u{1169}\u{1110}\u{1169}/2026";
    let mut files = vec![];
    for (stem, title) in [
        ("\u{1109}\u{1161}", "\u{c0ac}.jpg"),
        ("cafe\u{301}", "caf\u{e9}.jpg"),
    ] {
        file(&mut files, format!("{album}/{stem}.jpg"), jpeg(1));
        file(
            &mut files,
            format!("{album}/{stem}.jpg.supplemental-metadata.json"),
            sidecar(title, 1, ""),
        );
    }
    write_folder(&directory.0, &files);
    let mut source = open(Selection::Folder(directory.0.clone())).unwrap();
    assert_eq!(states(&source), ["media paired", "media paired"]);
    assert_eq!(copied(&mut source, 0).unwrap(), jpeg(1));

    // ZIP preserves the original spelling independently of the test volume.
    let zip = directory.0.join("decomposed.zip");
    write_zip(&zip, &files);
    let selection = Selection::Archives(vec![zip]);
    let current = open(selection.clone()).unwrap();
    let legacy = Source::open_version(selection, Limits::default(), 2).unwrap();
    assert_eq!(legacy.fingerprint, current.fingerprint);
    assert_eq!(states(&current), ["media paired", "media paired"]);
    assert_eq!(
        states(&legacy),
        [
            "media alone sidecar_missing",
            "notice sidecar_unmatched",
            "media alone sidecar_missing",
            "notice sidecar_unmatched",
        ]
    );
}

#[test]
fn duplicate_zip_paths_stay_distinct_and_unpaired() {
    let directory = TempDirectory::new();
    let mut files = vec![];
    pair(&mut files, ENGLISH, "a.jpg", jpeg(1));
    file(&mut files, format!("{ENGLISH}/Z.jpg"), jpeg(2));
    let zip = directory.0.join("a.zip");
    write_zip(&zip, &files);
    // The writer refuses duplicates, so rename the entry in both headers.
    let mut bytes = fs::read(&zip).unwrap();
    let from = format!("{ENGLISH}/Z.jpg").into_bytes();
    for start in 0..bytes.len() - from.len() {
        if bytes[start..].starts_with(&from) {
            bytes[start + from.len() - 5] = b'a';
        }
    }
    fs::write(&zip, bytes).unwrap();
    let mut source = open(Selection::Archives(vec![zip])).unwrap();
    assert_eq!(
        states(&source),
        [
            "media alone duplicate_path",
            "notice sidecar_unmatched",
            "media alone duplicate_path",
        ]
    );
    assert_eq!(copied(&mut source, 0).unwrap(), jpeg(1));
    assert_eq!(copied(&mut source, 2).unwrap(), jpeg(2));
}

#[test]
fn tgz_scans_each_part_once_for_inventory_and_once_for_media() {
    let directory = TempDirectory::new();
    let mut files = vec![];
    for number in 0..40 {
        pair(
            &mut files,
            ENGLISH,
            &format!("{number:02}.jpg"),
            jpeg(number),
        );
    }
    let parts = write_parts(&directory.0, "tgz", &files, 20, write_tgz);
    let mut source = open(Selection::Archives(parts)).unwrap();
    assert_eq!(source.tar_scans, 4);
    for position in 0..40 {
        copied(&mut source, position).unwrap();
    }
    assert_eq!(source.tar_scans, 8);
    // Going back is allowed and costs one more scan of that part.
    copied(&mut source, 39).unwrap();
    assert_eq!(source.tar_scans, 9);
}

/// Cancels its source after the first write.
struct Canceling(Cancel, usize);

impl Write for Canceling {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.set();
        self.1 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_canceled_job_stops_hashing_copying_and_verifying() {
    let root = TempDirectory::new();
    let mut files = vec![];
    let mut large = jpeg(1);
    // Several read blocks, in bytes that gzip and ZIP cannot shrink away.
    let mut state = 1u32;
    large.extend(
        std::iter::repeat_with(|| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .take(6 << 20),
    );
    pair(&mut files, ENGLISH, "large.jpg", large.clone());
    let folder = root.0.join("folder");
    write_folder(&folder, &files);
    let (zip, tgz) = (root.0.join("export.zip"), root.0.join("export.tgz"));
    write_zip(&zip, &files);
    write_tgz(&tgz, &files);
    for selection in [
        Selection::Folder(folder),
        Selection::Archives(vec![zip]),
        Selection::Archives(vec![tgz]),
    ] {
        assert_eq!(check(&selection), Ok(()));
        let cancel = Cancel::default();
        let limits = Limits {
            cancel: cancel.clone(),
            ..Limits::default()
        };
        let mut source = Source::open(selection.clone(), limits.clone()).unwrap();
        let position = source
            .work
            .iter()
            .position(|work| matches!(work.item, Item::Media { .. }))
            .unwrap();
        let mut output = Canceling(cancel, 0);
        assert!(matches!(
            source.copy_media(position, &mut output),
            Err(CopyError::Source(Interruption::NotRunning))
        ));
        assert!(output.1 < large.len(), "copied {} bytes", output.1);
        assert_eq!(source.verify_unchanged(), Err(Interruption::NotRunning));
        assert_eq!(
            Source::open(selection, limits).err(),
            Some(Interruption::NotRunning)
        );
    }
}

#[test]
fn counts_takeout_file_entries_before_decoding() {
    use agr_domain::import::TakeoutFileCounts;

    let directory = TempDirectory::new();
    let mut files = vec![];
    let photo = jpeg(1);
    pair(&mut files, ENGLISH, "photo.JPG", photo.clone());
    pair(&mut files, &format!("{ENGLISH}/Album"), "copy.jpg", photo);
    pair(&mut files, ENGLISH, "video.MOV", b"damaged video".to_vec());
    file(&mut files, format!("{ENGLISH}/unrecognized.bin"), vec![1]);
    pair(
        &mut files,
        &format!("{ENGLISH}/Trash"),
        "deleted.png",
        jpeg(2),
    );
    file(&mut files, "Takeout/Drive/other.jpg".into(), jpeg(3));
    write_folder(&directory.0, &files);
    let expected = TakeoutFileCounts {
        photos: 2,
        videos: 1,
        other: 1,
    };
    assert_eq!(
        open(Selection::Folder(directory.0.clone()))
            .unwrap()
            .file_counts(),
        expected
    );
    for (extension, write) in [("zip", write_zip as fn(&Path, &Files)), ("tgz", write_tgz)] {
        let parts = write_parts(&directory.0, extension, &files, 2, write);
        let source = open(Selection::Archives(parts)).unwrap();
        assert_eq!(source.file_counts(), expected);
    }
}

fn recorded(source: &Source) -> Vec<Original> {
    let media = source.work.iter().filter_map(|work| match &work.item {
        Item::Media { digest, .. } => Some(Original {
            path: work.path.clone(),
            locator: work.locator.clone(),
            bytes: work.bytes,
            digest: *digest,
        }),
        _ => None,
    });
    media.collect()
}

#[test]
fn one_original_is_read_from_every_kind_of_export() {
    let root = TempDirectory::new();
    let files = sample();
    let folder = root.0.join("folder");
    write_folder(&folder, &files);
    let zips = write_parts(&root.0, "zip", &files, 3, write_zip);
    let tgzs = write_parts(&root.0, "tgz", &files, 3, write_tgz);
    let limits = Limits::default();
    let mut parts = HashMap::new();
    for selection in [
        Selection::Folder(folder.clone()),
        Selection::Archives(zips.clone()),
        Selection::Archives(tgzs.clone()),
    ] {
        let originals = recorded(&open(selection.clone()).unwrap());
        assert_eq!(originals.len(), 3);
        for original in &originals {
            let expected = &files.iter().find(|file| file.0 == original.path).unwrap().1;
            let read = read_original(&selection, original, &mut parts, &limits);
            assert_eq!(read.as_ref(), Ok(expected), "{selection:?}");
            let other = Original {
                digest: Digest::of(b"other"),
                ..original.clone()
            };
            let read = read_original(&selection, &other, &mut parts, &limits);
            assert_eq!(read, Err(Interruption::SourceChanged));
            let outside = Original {
                path: format!("Takeout/../{}", original.path),
                ..original.clone()
            };
            let read = read_original(&selection, &outside, &mut parts, &limits);
            assert_eq!(read, Err(Interruption::SourceChanged));
        }
        let stopped = Limits::default();
        stopped.cancel.set();
        let read = read_original(&selection, &originals[0], &mut parts, &stopped);
        assert_eq!(read, Err(Interruption::NotRunning));
        let large = Original {
            bytes: ORIGINAL_BYTES + 1,
            ..originals[0].clone()
        };
        let read = read_original(&selection, &large, &mut parts, &limits);
        assert_eq!(read, Err(Interruption::LimitExceeded));
    }
    // Each archive's digest leads to its file.
    assert_eq!(parts.len(), zips.len() + tgzs.len());
    // Without one part, the photos in the others can still be read.
    for paths in [zips, tgzs] {
        let selection = Selection::Archives(paths.clone());
        let originals = recorded(&open(selection.clone()).unwrap());
        fs::remove_file(&paths[0]).unwrap();
        let read: Vec<_> = originals
            .iter()
            .map(|original| read_original(&selection, original, &mut parts, &limits))
            .collect();
        assert!(read.iter().any(|read| read.is_ok()));
        assert!(read.contains(&Err(Interruption::SourceUnavailable)));
    }
    let selection = Selection::Folder(folder.clone());
    let originals = recorded(&open(selection.clone()).unwrap());
    let path = folder.join(&originals[0].path);
    fs::remove_file(&path).unwrap();
    let mut read = |original| read_original(&selection, original, &mut parts, &limits);
    assert_eq!(read(&originals[0]), Err(Interruption::SourceUnavailable));
    symlink(folder.join(&originals[1].path), &path).unwrap();
    assert_eq!(read(&originals[0]), Err(Interruption::SourceChanged));
}

/// Run by hand: `cargo test -p agr-takeout --release one_original_from_a_large -- --ignored --nocapture`.
#[test]
#[ignore = "writes 1 GB of synthetic archives"]
fn one_original_from_a_large_tgz_export() {
    let root = TempDirectory::new();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    // Compresses by a few percent, as photos do, so every byte is decoded.
    let mut photo = |bytes: usize| -> Vec<u8> {
        std::iter::repeat_with(|| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let byte = (state >> 32) as u8;
            if state.is_multiple_of(6) {
                byte & 0x0f
            } else {
                byte
            }
        })
        .take(bytes)
        .collect()
    };
    let paths: Vec<_> = (1..=4)
        .map(|part| {
            let files: Files = (0..64)
                .map(|i| (format!("{ENGLISH}/{part}-{i}.jpg"), photo(4 << 20)))
                .collect();
            let path = root.0.join(format!("{PART}{part:03}.tgz"));
            write_tgz(&path, &files);
            let last = files.into_iter().last().unwrap();
            (path, last)
        })
        .collect();
    let (last_path, bytes) = paths[3].1.clone();
    let original = Original {
        path: last_path,
        locator: "digest/0/63".into(),
        bytes: bytes.len() as u64,
        digest: Digest::of(&bytes),
    };
    let size: u64 = paths
        .iter()
        .map(|(path, _)| fs::metadata(path).unwrap().len())
        .sum();
    let mut parts = HashMap::new();
    let selection = Selection::Archives(paths.iter().map(|(path, _)| path.clone()).collect());
    let mut time = || {
        let began = std::time::Instant::now();
        let read = read_original(&selection, &original, &mut parts, &Limits::default());
        assert!(read == Ok(bytes.clone()));
        began.elapsed()
    };
    println!(
        "last photo of {} MB in 4 parts: first read {:?}, once its part is known {:?}",
        size >> 20,
        time(),
        time()
    );
}
