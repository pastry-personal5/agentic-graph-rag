//! Render the encoder qualification inputs through the production thumbnail path.
//!
//! Usage: cargo run -p agr-media --example encoder_thumbnails -- <input-dir> <output-dir>

use agr_domain::media::MediaDecoder;
use agr_media::NativeMedia;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let input = PathBuf::from(args.next().ok_or("missing input directory")?);
    let output = PathBuf::from(args.next().ok_or("missing output directory")?);
    if args.next().is_some() || input == output {
        return Err("expected distinct input and output directories".into());
    }
    fs::create_dir_all(&output)?;
    let mut count = 0;
    for entry in fs::read_dir(input)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let media = NativeMedia
            .read(&entry.path())
            .map_err(|issue| format!("unable to decode {:?}: {issue:?}", entry.file_name()))?;
        let thumbnail = media.thumbnail.ok_or("photo has no thumbnail")?;
        if media.kind != "photo" {
            return Err("encoder qualification only accepts photos".into());
        }
        fs::write(output.join(entry.file_name()), thumbnail.jpeg)?;
        count += 1;
    }
    println!("Rendered {count} native thumbnails");
    Ok(())
}
