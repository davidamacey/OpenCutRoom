use std::process::Command as Program;

use super::*;

fn timeline(clip: &Value) -> Value {
    let next = json!({ "id": "next", "kind": "media", "mediaId": "m2", "timelineIn": 50, "sourceIn": 0, "sourceOut": 1,
        "transitionIn": { "type": "dissolve", "duration": 0.8 } });
    json!({ "tracks": [{ "id": "v1", "kind": "video", "clips": [next, clip] },
    { "id": "a1", "kind": "audio", "clips": [
        { "id": "s", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 0, "sourceOut": 1, "speed": 0.5 }
    ]}]})
}

fn slowed(extra: &Value) -> Value {
    let mut clip = json!({ "id": "c", "kind": "media", "mediaId": "m1", "timelineIn": 0, "sourceIn": 2, "sourceOut": 5,
        "speed": 0.25 });
    clip.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    clip
}

fn find(extra: &Value) -> Result<SlowClip, VoiceError> {
    SlowClip::find(&timeline(&slowed(extra)), "c")
}

fn media(extra: &Value) -> MediaInfo {
    let mut media = json!({ "name": "run.mov", "kind": "video", "fps": 30.0, "duration": 5.1, "hasAudio": true });
    media.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    serde_json::from_value(media).unwrap()
}

#[test]
fn a_quarter_speed_clip_gets_four_times_the_pictures_and_keeps_its_place() {
    let clip = find(&json!({})).unwrap();
    let copy = clip.copy(&media(&json!({})), 30.0).unwrap();
    assert!((copy.rate - 120.0).abs() < 1e-9 && copy.sound);
    // The next clip's transition shows 0.2 s more of the file, which has only 0.1 s left.
    assert!((copy.start - 2.0).abs() < 1e-9 && (copy.length - 3.1).abs() < 1e-9, "{copy:?}");
    let op = clip.swap(&copy, "new");
    let patch = json!({ "mediaId": "new", "sourceIn": 0.0, "sourceOut": 3.0, "audioTrack": 0 });
    assert_eq!(op, json!({ "op": "updateClip", "clipId": "c", "patch": patch }));
}

#[test]
fn a_followed_mask_goes_along_to_the_copy_on_the_copys_clock() {
    let mask = json!({ "mediaId": "mask-1", "sourceStart": 2.5, "use": "effects", "invert": true, "feather": 0.01,
        "grow": -0.02 });
    let clip = find(&json!({ "subjectMask": mask })).unwrap();
    let copy = clip.copy(&media(&json!({})), 30.0).unwrap();
    // The copy starts at second 2 of the file, so the mask's first frame sits half a second into it.
    let mut moved = mask.clone();
    moved["sourceStart"] = json!(0.5);
    assert_eq!(clip.swap(&copy, "new")["patch"]["subjectMask"], moved);
    // A mask that starts before the part that is copied sits below 0 on the copy's clock.
    let early = find(&json!({ "subjectMask": { "mediaId": "mask-1", "sourceStart": 0.5 } })).unwrap();
    assert_eq!(early.swap(&copy, "new")["patch"]["subjectMask"]["sourceStart"], json!(-1.5));
}

#[test]
fn a_transition_keeps_the_footage_it_shows() {
    let fades_in = json!({ "transitionIn": { "type": "dissolve", "duration": 1.0 }, "reverse": true });
    let clip = find(&fades_in).unwrap();
    let copy = clip.copy(&media(&json!({ "duration": 9.0 })), 30.0).unwrap();
    // Played backwards, what comes before the clip is what follows it in the file.
    assert!((copy.start - 1.8).abs() < 1e-9 && (copy.length - 3.45).abs() < 1e-9, "{copy:?}");
    assert!((clip.swap(&copy, "new")["patch"]["sourceIn"].as_f64().unwrap() - 0.2).abs() < 1e-9);
}

#[test]
fn a_ramp_gets_the_pictures_its_slowest_part_needs() {
    let ramp = json!({ "speed": 1, "speedKeyframes": [{ "time": 0, "speed": 1 }, { "time": 1, "speed": 0.5 }] });
    let copy = find(&ramp).unwrap().copy(&media(&json!({})), 25.0).unwrap();
    assert!((copy.rate - 50.0).abs() < 1e-9);
}

#[test]
fn what_cannot_be_made_smooth_says_why() {
    let refused = |extra: &Value| find(extra).unwrap_err().to_string();
    assert!(refused(&json!({ "speed": 1 })).contains("Slow the clip down"));
    assert!(refused(&json!({ "freezeFrame": true })).contains("held frame"));
    // 15 s at a quarter speed is a minute; a little more is too long.
    assert!(find(&json!({ "sourceOut": 17 })).is_ok());
    assert!(refused(&json!({ "sourceOut": 17.1 })).contains("at most 60 seconds"));
    assert!(SlowClip::find(&timeline(&slowed(&json!({}))), "s").unwrap_err().to_string().contains("video clip"));
    assert!(matches!(SlowClip::find(&timeline(&slowed(&json!({}))), "gone"), Err(VoiceError::NotFound(_))));

    let clip = find(&json!({})).unwrap();
    let refused = |extra: &Value| clip.copy(&media(extra), 30.0).unwrap_err().to_string();
    assert!(refused(&json!({ "fps": 120.0 })).contains("smooth already"));
    assert!(refused(&json!({ "kind": "image" })).contains("video clip"));
    assert!(refused(&json!({ "hasAlpha": true })).contains("transparency"));
    assert!(refused(&json!({ "color": { "log": "S-Log3" } })).contains("Log"));
}

fn run(program: &str, args: &[&str], file: &Path) -> Vec<u8> {
    let out = Program::new(program).args(args).arg(file).output().expect("these tests need ffmpeg on PATH");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

/// A bright bar that moves 4 pixels a picture at 30 a second, for one second, with a tone.
fn moving_bar(file: &Path) {
    let picture = "color=black:s=128x64:r=30:d=1[b];color=white:s=16x64:r=30:d=1[w];[b][w]overlay=x=4*n:y=0";
    let args = ["-v", "error", "-f", "lavfi", "-i", "sine=440:d=1", "-filter_complex", picture, "-c:v", "libx264"];
    run("ffmpeg", &[&args[..], &["-c:a", "aac", "-t", "1"]].concat(), file);
}

/// Where the bar's middle is in each picture.
fn middles(file: &Path) -> Vec<f64> {
    let program = Program::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-f", "rawvideo", "-pix_fmt", "gray", "pipe:1"])
        .output()
        .unwrap();
    let middle = |picture: &[u8]| {
        let row = &picture[32 * 128..33 * 128];
        let (sum, weight) = row.iter().zip(0_u32..).fold((0.0, 0.0), |(sum, weight), (light, x)| {
            let light = f64::from(light.saturating_sub(40));
            (sum + light * f64::from(x), weight + light)
        });
        sum / weight
    };
    program.stdout.as_chunks::<{ 128 * 64 }>().0.iter().map(|p| middle(p)).collect()
}

#[tokio::test]
async fn thirty_pictures_a_second_at_quarter_speed_get_true_pictures_in_between() {
    let dir = tempfile::tempdir().unwrap();
    let (input, out) = (dir.path().join("in.mp4"), dir.path().join("out.mov"));
    moving_bar(&input);
    // Up to the very end of the file.
    let clip = find(&json!({ "sourceIn": 0.5, "sourceOut": 1.0 })).unwrap();
    let copy = clip.copy(&media(&json!({ "duration": 1.0 })), 30.0).unwrap();
    let steps = std::sync::Mutex::new(Vec::new());
    let report = |fraction: f64, _: &str| steps.lock().unwrap().push(fraction);
    make(Path::new("ffmpeg"), &input, &out, copy, Heard::One(0), &report, &CancellationToken::new()).await.unwrap();

    let middles = middles(&out);
    assert_eq!(middles.len(), 60, "half a second at 120 a second");
    // Away from the ends each picture is a quarter of the file's own step on from the one before: not a copy of it.
    for pair in middles[4..52].windows(2) {
        let step = pair[1] - pair[0];
        assert!((0.3..1.9).contains(&step), "a step of {step} in {middles:?}");
    }
    let streams =
        run("ffprobe", &["-v", "error", "-show_entries", "stream=codec_name,duration", "-of", "csv=p=0"], &out);
    let streams = String::from_utf8(streams).unwrap();
    assert!(streams.contains("h264,0.5") && streams.contains("pcm_s16le,0.5"), "{streams}");
    assert!(steps.lock().unwrap().iter().any(|f| *f > 0.9));
}

#[tokio::test]
async fn a_cancelled_or_failed_copy_ends_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let program = |name: &str, body: &str| {
        let program = dir.path().join(name);
        cutroom_core::fixtures::write_program(&program, &format!("#!/bin/sh\n{body}\n")).unwrap();
        program
    };
    let copy = Copy { start: 0.0, length: 1.0, rate: 120.0, sound: false };
    let (input, out) = (dir.path().join("in"), dir.path().join("out"));
    let cancel = CancellationToken::new();
    let failing = program("fails", "echo \"$0: no such codec\" >&2; exit 1");
    let failed = make(&failing, &input, &out, copy, Heard::One(0), &|_, _| {}, &cancel).await.unwrap_err();
    assert!(failed.to_string().contains("no such codec"), "{failed}");
    let slow = program("slow", "echo out_time_us=100000; exec sleep 60");
    // Cancelled once it is under way.
    let stop = |_: f64, _: &str| cancel.cancel();
    let ended = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        make(&slow, &input, &out, copy, Heard::One(0), &stop, &cancel),
    );
    assert!(matches!(ended.await.expect("ffmpeg was waited for"), Err(VoiceError::Cancelled)));
}
