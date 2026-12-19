//! Emit one native DINOv2 embedding per retained thumbnail for qualification.
use agr_domain::similarity::PhotoEncoder;
use agr_media::photo_encoder::Dinov2;
use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::PathBuf,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let model = env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("supply the Core ML package path")?;
    let encoder = Dinov2::new(model);
    encoder.prepare().map_err(|error| format!("{error:?}"))?;
    let stdout = io::stdout().lock();
    let mut output = io::BufWriter::new(stdout);
    for line in io::stdin().lock().lines() {
        let jpeg = fs::read(line?)?;
        let vector = encoder
            .encode(&jpeg)
            .map_err(|error| format!("{error:?}"))?;
        serde_json::to_writer(&mut output, vector.values().as_slice())?;
        writeln!(output)?;
    }
    Ok(())
}
