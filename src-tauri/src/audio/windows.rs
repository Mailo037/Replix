//! Windows: WASAPI. Process loopback captures one app's process tree on its own.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use wasapi::{
    AudioClient, AudioSessionManager, DeviceEnumerator, DeviceState, Direction, SampleType, SessionState, StreamMode,
    WaveFormat,
};

use super::{InputDevice, Source, CHANNELS, RATE};

/// Sets the calling thread up for audio (COM in the multithreaded apartment).
pub fn init_thread() {
    let _ = wasapi::initialize_mta();
}

fn open(source: &Source) -> anyhow::Result<AudioClient> {
    Ok(match source {
        Source::Process(pid) => AudioClient::new_application_loopback_client(*pid, true)?,
        Source::Mic(id) => {
            let devices = DeviceEnumerator::new()?;
            // A microphone that was unplugged falls back to the default one.
            let chosen = id
                .as_deref()
                .and_then(|id| devices.get_device(id).ok())
                .filter(|d| matches!(d.get_state(), Ok(DeviceState::Active)));
            match chosen {
                Some(device) => device,
                None => devices.get_default_device(&Direction::Capture)?,
            }
            .get_iaudioclient()?
        }
        // Capturing from a render device is loopback.
        Source::Desktop => DeviceEnumerator::new()?.get_default_device(&Direction::Render)?.get_iaudioclient()?,
    })
}

/// Runs a capture stream until `stop`, handing each batch of samples to `sink`.
pub fn stream(source: &Source, stop: &AtomicBool, mut sink: impl FnMut(&mut Vec<f32>)) -> anyhow::Result<()> {
    init_thread();
    let format = WaveFormat::new(32, 32, &SampleType::Float, RATE, CHANNELS, None);
    let mut client = open(source)?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    client.initialize_client(&format, &Direction::Capture, &mode)?;
    let event = client.set_get_eventhandle()?;
    let reader = client.get_audiocaptureclient()?;
    client.start_stream()?;
    let mut bytes: VecDeque<u8> = VecDeque::new();
    let mut floats: Vec<f32> = Vec::new();
    while !stop.load(Ordering::Relaxed) {
        // A silent process sends no events; the pipe writer fills the gap.
        // A disconnected device can stop signalling too. Check for errors even on timeout
        // so the router can reopen the stream.
        let _ = event.wait_for_event(100);
        while let Some(frames) = reader.get_next_packet_size()? {
            if frames == 0 {
                break;
            }
            reader.read_from_device_to_deque(&mut bytes)?;
        }
        if bytes.is_empty() {
            continue;
        }
        let whole = bytes.len() / 4 * 4;
        floats.clear();
        // Usually contiguous already, so this neither moves nor allocates.
        floats.extend(bytes.make_contiguous()[..whole].as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)));
        bytes.drain(..whole);
        sink(&mut floats);
    }
    let _ = client.stop_stream();
    Ok(())
}

/// Every active microphone, as Windows names it.
pub fn input_devices() -> Vec<InputDevice> {
    init_thread();
    let Ok(enumerator) = DeviceEnumerator::new() else { return Vec::new() };
    let default = enumerator.get_default_device(&Direction::Capture).and_then(|d| d.get_id()).ok();
    let Ok(devices) = enumerator.get_device_collection(&Direction::Capture) else { return Vec::new() };
    (&devices)
        .into_iter()
        .flatten()
        .filter_map(|d| {
            let id = d.get_id().ok()?;
            let name = d.get_friendlyname().unwrap_or_else(|_| "Microphone".into());
            Some(InputDevice { default: default.as_deref() == Some(id.as_str()), id, name })
        })
        .collect()
}

/// How long the output devices' session managers are kept between looks for apps playing
/// sound. Listing the devices and asking each for its manager takes about as long as the
/// look itself (some 6 ms with ten devices, every two seconds); a device plugged in
/// meanwhile is looked at this much later. Apps that already have a track are recorded
/// whatever device they play on.
const DEVICES_FOR: Duration = Duration::from_secs(10);

thread_local! {
    static MANAGERS: RefCell<Option<(Instant, Vec<AudioSessionManager>)>> = const { RefCell::new(None) };
}

fn session_managers() -> Vec<AudioSessionManager> {
    let Ok(enumerator) = DeviceEnumerator::new() else { return Vec::new() };
    let Ok(devices) = enumerator.get_device_collection(&Direction::Render) else { return Vec::new() };
    let count = devices.get_nbr_devices().unwrap_or(0);
    (0..count).filter_map(|i| devices.get_device_at_index(i).ok()?.get_iaudiosessionmanager().ok()).collect()
}

/// (pid, playing) for every audio session on every output device.
pub fn audio_sessions() -> Vec<(u32, bool)> {
    MANAGERS.with_borrow_mut(|kept| {
        if kept.as_ref().is_none_or(|(at, _)| at.elapsed() > DEVICES_FOR) {
            let managers = session_managers();
            // Nothing found may be a passing failure: asked again next time.
            *kept = (!managers.is_empty()).then(|| (Instant::now(), managers));
        }
        let mut out = Vec::new();
        let mut gone = false;
        for manager in kept.iter().flat_map(|(_, managers)| managers) {
            // A device that was unplugged: the list is made afresh next time.
            let Ok(sessions) = manager.get_audiosessionenumerator() else {
                gone = true;
                continue;
            };
            for j in 0..sessions.get_count().unwrap_or(0) {
                let Ok(session) = sessions.get_session(j) else { continue };
                let state = session.get_state().ok();
                if matches!(state, Some(SessionState::Expired) | None) {
                    continue;
                }
                if let Ok(pid) = session.get_process_id() {
                    out.push((pid, matches!(state, Some(SessionState::Active))));
                }
            }
        }
        if gone {
            *kept = None;
        }
        out
    })
}
