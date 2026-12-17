//! Several clips joined into one. Each is first exported as the editor would export it
//! (its draft, or its tracks as they start out), then the parts play one after another at
//! the first one's size, with one mixed sound track. The result is a new clip in the
//! library, with a marker named after each clip where it begins.

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

use crate::editor::{self, ExportRequest, Preset};
use crate::encoder::Encoder;
use crate::ffmpeg;
use crate::library::{Draft, Marker, Meta, TrackEdit};
use crate::settings::TrackDefault;

/// One clip of the montage.
pub struct Part {
    pub source: PathBuf,
    pub meta: Meta,
}

/// How a part is exported: its draft, or else the whole clip with its tracks as the settings
/// say they start (the same rule as the editor's page).
pub fn request_for(meta: &Meta, defaults: &[TrackDefault]) -> ExportRequest {
    let draft = meta.draft.clone().unwrap_or_else(|| Draft {
        trim_start: 0.0,
        trim_end: meta.duration,
        tracks: meta.tracks.iter().map(|t| starting_edit(defaults, t)).collect(),
        cuts: Vec::new(),
        splits: Vec::new(),
        vertical: false,
        crop_x: 0.5,
        crop_y: 0.5,
        crop_scale: 1.0,
        master_volume: 1.0,
        speeds: Vec::new(),
        texts: Vec::new(),
    });
    ExportRequest {
        trim_start: draft.trim_start,
        trim_end: if draft.trim_end > draft.trim_start { draft.trim_end } else { meta.duration },
        tracks: draft.tracks,
        preset: Preset::Original,
        cuts: draft.cuts,
        vertical: draft.vertical,
        crop_x: draft.crop_x,
        crop_y: draft.crop_y,
        crop_scale: draft.crop_scale,
        master_volume: draft.master_volume,
        speeds: draft.speeds,
        texts: draft.texts,
    }
}

/// A track's default: its program's own, else its kind's, else as recorded.
fn starting_edit(defaults: &[TrackDefault], track: &crate::library::TrackMeta) -> TrackEdit {
    let kind = serde_json::to_value(track.kind).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    let program = match kind.as_str() {
        "mic" | "desktop" => None,
        _ => track.exe.as_deref().map(|p| crate::platform::exe_name(p).to_lowercase()),
    };
    let found = program.and_then(|p| defaults.iter().find(|d| d.key == p)).or_else(|| defaults.iter().find(|d| d.key == kind));
    TrackEdit {
        enabled: found.is_none_or(|d| d.enabled),
        volume: found.map_or(1.0, |d| d.volume),
        start: None,
        end: None,
        removed: false,
        silent: Vec::new(),
    }
}

/// Where the clip's own markers land in its export: their place within the parts that are
/// kept, or nowhere if they were cut away.
fn markers_in(request: &ExportRequest, markers: &[Marker]) -> Vec<Marker> {
    let kept = editor::kept(request);
    markers
        .iter()
        .filter_map(|m| {
            let at = m.at - request.trim_start.max(0.0);
            let mut before = 0.0;
            for (a, b) in &kept {
                if at >= *a && at <= *b {
                    return Some(Marker { at: before + at - a, ..m.clone() });
                }
                before += b - a;
            }
            None
        })
        .collect()
}

/// What the montage is made of, once each part is exported: its length and markers.
struct Made {
    duration: f64,
    markers: Vec<Marker>,
}

/// Joins `parts` into `out`. `work` is a folder for the parts' own exports, emptied by the
/// caller. Says how long the montage is and where its markers are.
pub fn combine(
    parts: &[Part],
    defaults: &[TrackDefault],
    encoder: &Encoder,
    work: &Path,
    out: &Path,
    on_progress: impl Fn(f64),
    cancelled: &dyn Fn() -> bool,
) -> Result<(f64, Vec<Marker>)> {
    if parts.len() < 2 {
        bail!(crate::i18n::tr("Pick at least two videos to combine."));
    }
    std::fs::create_dir_all(work)?;
    let requests: Vec<ExportRequest> = parts.iter().map(|p| request_for(&p.meta, defaults)).collect();

    // Probe source headers in parallel so we know the final size and highest frame rate
    // up front: every part is then encoded once at those exact settings and concatenated
    // losslessly with `-c copy`, instead of encoding every clip twice.
    let infos: Vec<ffmpeg::MediaInfo> = std::thread::scope(|scope| {
        let jobs: Vec<_> = parts
            .iter()
            .map(|p| scope.spawn(|| ffmpeg::probe(&p.source).unwrap_or_default()))
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
    });
    let (width, height) = if requests[0].vertical {
        (1080, 1920)
    } else {
        let w = if infos[0].width > 0 { infos[0].width } else { parts[0].meta.width };
        let h = if infos[0].height > 0 { infos[0].height } else { parts[0].meta.height };
        (w.max(2) & !1, h.max(2) & !1)
    };
    let fps = infos.iter().map(|i| i.fps).fold(0.0, f64::max).clamp(24.0, 120.0).round();

    // If every clip has identical H.264 stream parameters, matching size/fps, no video
    // edits, and keyframe-aligned trim start, stream-copy all video without re-encoding.
    let copy_video_for_concat = infos[0].video_codec.as_deref() == Some("h264")
        && infos[0].video_profile.is_some()
        && infos[0].pix_fmt.is_some()
        && parts.iter().zip(&requests).zip(&infos).all(|((part, req), info)| {
            let start = req.trim_start.max(0.0);
            let untouched = !req.vertical
                && req.texts.iter().all(|t| t.png.is_empty() || t.end <= t.start)
                && editor::kept(req).len() == 1
                && editor::pieces(req).iter().all(|p| p.2 >= 1.0);
            let matching = info.video_codec.as_deref() == Some("h264")
                && info.video_profile == infos[0].video_profile
                && info.pix_fmt == infos[0].pix_fmt
                && info.width == width
                && info.height == height
                && (info.fps - fps).abs() < 0.5;
            untouched && matching && ffmpeg::has_keyframe_near(&part.source, start, 0.05)
        });

    let target = editor::ExportTarget {
        video: (!copy_video_for_concat).then_some((width, height, fps)),
        for_concat: true,
        copy_video_for_concat,
    };
    let total_parts = parts.len() as f64;
    let mut made = Vec::with_capacity(parts.len());
    for (i, (part, request)) in parts.iter().zip(&requests).enumerate() {
        let file = work.join(format!("part{i}.ts"));
        let names: Vec<String> = part.meta.tracks.iter().map(|t| t.name.clone()).collect();
        editor::export_with(
            &part.source,
            request,
            &names,
            encoder,
            &file,
            &target,
            |p| on_progress(((i as f64 + p) / total_parts) * 0.98),
            cancelled,
        )?;
        let planned: f64 = editor::pieces(request).iter().map(|(a, b, f)| (b - a) / f).sum();
        let duration = ffmpeg::probe(&file).ok().map(|m| m.duration).filter(|&d| d > 0.0).unwrap_or(planned);
        let mut markers = vec![Marker { at: 0.0, name: part.meta.title.clone(), icon: String::new() }];
        markers.extend(markers_in(request, &part.meta.markers));
        made.push(Made { duration, markers });
    }

    let length: f64 = made.iter().map(|m| m.duration).sum();
    let list_path = work.join("list.txt");
    let list_body: String = (0..made.len()).map(|i| format!("file 'part{i}.ts'\n")).collect();
    std::fs::write(&list_path, list_body)?;

    let room = ffmpeg::moov_room(length, fps as u32, 1);
    let base: Vec<String> = vec![
        "-hide_banner".into(),
        "-loglevel".into(),
        "error".into(),
        "-nostdin".into(),
        "-progress".into(),
        "pipe:1".into(),
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        ffmpeg::path_arg(&list_path),
        "-c".into(),
        "copy".into(),
        "-bsf:a".into(),
        "aac_adtstoasc".into(),
    ];
    let mut args = base.clone();
    args.extend(["-moov_size".into(), room.to_string(), "-f".into(), "mp4".into(), "-y".into(), ffmpeg::path_arg(out)]);
    let joined = editor::run(&args, length, out, |p| on_progress(0.98 + p * 0.02), cancelled);
    match joined {
        Ok(()) => {}
        Err(e) if e.to_string().contains("reserved_moov_size is too small") => {
            log::warn!("montage reserved moov_size too small, retrying with +faststart");
            let mut retry = base;
            retry.extend(["-movflags".into(), "+faststart".into(), "-f".into(), "mp4".into(), "-y".into(), ffmpeg::path_arg(out)]);
            editor::run(&retry, length, out, |p| on_progress(0.98 + p * 0.02), cancelled)?;
        }
        Err(e) => return Err(e),
    }

    let mut markers = Vec::new();
    let mut offset = 0.0;
    for m in &made {
        markers.extend(m.markers.iter().map(|k| Marker { at: offset + k.at, ..k.clone() }));
        offset += m.duration;
    }
    Ok((length, markers))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::TrackMeta;
    use std::process::Command;

    fn clip(dir: &Path, name: &str, size: &str, sound: bool, seconds: u32) -> PathBuf {
        let path = dir.join(name);
        let mut args: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"].map(String::from).into();
        args.push(format!("testsrc2=size={size}:rate=30"));
        if sound {
            args.extend(["-f", "lavfi", "-i", "sine=f=440:r=48000"].map(String::from));
        }
        args.extend(["-t".into(), seconds.to_string(), "-c:v".into(), "libx264".into(), "-preset".into(), "ultrafast".into()]);
        if sound {
            args.extend(["-c:a", "aac"].map(String::from));
        }
        args.push(path.to_string_lossy().into_owned());
        assert!(Command::new("ffmpeg").args(&args).status().unwrap().success());
        path
    }

    fn meta(title: &str, seconds: f64, sound: bool, draft: Option<Draft>) -> Meta {
        Meta {
            title: title.into(),
            duration: seconds,
            tracks: if sound { vec![TrackMeta { name: "Game".into(), kind: crate::audio::TrackKind::Game, exe: None }] } else { Vec::new() },
            draft,
            markers: vec![Marker::at(1.5)],
            ..Default::default()
        }
    }

    /// Clips of different sizes, one silent and one trimmed, join into one at the first
    /// clip's size, as long as what each exports, with a marker where each begins.
    #[test]
    fn clips_join_at_the_first_size() {
        if ffmpeg::missing_for_test() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("replix-montage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let trimmed = Draft {
            trim_start: 1.0,
            trim_end: 3.0,
            tracks: vec![TrackEdit { enabled: true, volume: 1.0, start: None, end: None, removed: false, silent: Vec::new() }],
            cuts: Vec::new(),
            splits: Vec::new(),
            vertical: false,
            crop_x: 0.5,
            crop_y: 0.5,
            crop_scale: 1.0,
            master_volume: 1.0,
            speeds: Vec::new(),
            texts: Vec::new(),
        };
        let parts = [
            Part { source: clip(&dir, "a.mp4", "320x180", true, 3), meta: meta("First", 3.0, true, None) },
            Part { source: clip(&dir, "b.mp4", "160x120", false, 2), meta: meta("Second", 2.0, false, None) },
            Part { source: clip(&dir, "c.mp4", "320x180", true, 4), meta: meta("Third", 4.0, true, Some(trimmed)) },
        ];
        let out = dir.join("montage.mp4");
        let (length, markers) =
            combine(&parts, &[], crate::encoder::software(), &dir.join("work"), &out, |_| {}, &|| false).unwrap();
        let info = ffmpeg::probe(&out).unwrap();
        assert_eq!((info.width, info.height), (320, 180));
        assert_eq!(info.audio_channels.len(), 1);
        assert!((info.duration - 7.0).abs() < 0.3, "{}", info.duration);
        assert!((length - 7.0).abs() < 0.3);
        let names: Vec<(String, f64)> = markers.iter().map(|m| (m.name.clone(), (m.at * 10.0).round() / 10.0)).collect();
        // Each clip's start, and each clip's own marker at 1.5 s where it was kept: the
        // trimmed one starts at 1.0, so its marker lands 0.5 s into it.
        assert_eq!(
            names,
            [("First".into(), 0.0), ("".into(), 1.5), ("Second".into(), 3.0), ("".into(), 4.5), ("Third".into(), 5.0), ("".into(), 5.5)]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn markers_follow_trim_and_cuts() {
        let request = ExportRequest { cuts: vec![[2.0, 4.0]], ..request_for(&meta("x", 10.0, false, None), &[]) };
        let moved = markers_in(&request, &[Marker::at(1.0), Marker::at(3.0), Marker::at(5.0)]);
        assert_eq!(moved.iter().map(|m| m.at).collect::<Vec<_>>(), [1.0, 3.0]);
    }
}
