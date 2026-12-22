//! Windows application loopback (build 20348+). There is deliberately no
//! IMMDevice or endpoint fallback. The capture thread owns every COM object.
use super::{Audio, NowPlaying, ISOLATE, LOST, SEEK};
use std::sync::mpsc;
use std::time::Duration;
use windows::core::{implement, Interface, HRESULT, PROPVARIANT};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_TIMEOUT};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::System::Variant::VT_BLOB;

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Complete(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Complete {
    fn ActivateCompleted(&self, _: Option<&IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

fn capture(pid: u32, tx: mpsc::SyncSender<Vec<u8>>) -> windows::core::Result<()> {
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let (wake, ready) = mpsc::channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Complete(wake).into();
    // SAFETY: the blob borrows our activation parameters for the call. The API
    // copies them. Never PropVariantClear a pointer to a Rust stack value.
    let operation = unsafe {
        let mut raw = *PROPVARIANT::new().as_raw();
        raw.Anonymous.Anonymous.vt = VT_BLOB.0;
        raw.Anonymous.Anonymous.Anonymous.blob =
            windows_core::imp::BLOB { cbSize: std::mem::size_of_val(&params) as u32, pBlobData: std::ptr::addr_of_mut!(params).cast() };
        let request = std::mem::ManuallyDrop::new(PROPVARIANT::from_raw(raw));
        ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*request), &handler)?
    };
    ready.recv_timeout(Duration::from_secs(5)).map_err(|_| E_FAIL)?;
    // SAFETY: we are on the COM worker. The completed operation owns the
    // returned interface. Each WASAPI buffer is copied before we release it.
    unsafe {
        let (mut hr, mut interface) = (HRESULT::default(), None);
        operation.GetActivateResult(&mut hr, &mut interface)?;
        hr.ok()?;
        let client: IAudioClient = interface.ok_or(E_FAIL)?.cast()?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: super::RATE,
            nAvgBytesPerSec: super::RATE * super::STRIDE,
            nBlockAlign: super::STRIDE as u16,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 1_000_000, 0, &format, None)?;
        let input: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let mut first = true;
        loop {
            if input.GetNextPacketSize()? == 0 {
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            let (mut ptr, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            input.GetBuffer(&mut ptr, &mut frames, &mut flags, None, None)?;
            let len = frames as usize * super::STRIDE as usize;
            let data =
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || ptr.is_null() { vec![0; len] } else { std::slice::from_raw_parts(ptr, len).to_vec() };
            input.ReleaseBuffer(frames)?;
            if !first && flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
                return Err(E_FAIL.into());
            }
            first = false;
            if !data.is_empty() && tx.send(data).is_err() {
                break;
            }
        }
        client.Stop()
    }
}

pub(super) struct Stream {
    wanted: NowPlaying,
    process: HANDLE,
    pub audio: Audio,
}

impl Stream {
    pub fn connected(&self) -> Result<(), String> {
        // SAFETY: this handle is owned for the entire recording.
        if unsafe { WaitForSingleObject(self.process, 0) } == WAIT_TIMEOUT {
            Ok(())
        } else {
            Err(LOST.into())
        }
    }

    pub fn now(&self) -> Option<NowPlaying> {
        crate::music::export_track(self.wanted.clone(), false)
    }

    pub fn restart(&self, _: f32) -> Result<(), String> {
        while self.audio.try_recv().is_ok() {}
        crate::music::export_track(self.wanted.clone(), true).map(|_| ()).ok_or(SEEK.into())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: OpenProcess returned this handle only to us.
        unsafe {
            let _ = CloseHandle(self.process);
        }
    }
}

pub(super) fn open(rt: &tokio::runtime::Handle, track: &NowPlaying) -> Result<Stream, String> {
    let app = track.app.to_lowercase();
    let name = app.rsplit('!').next().unwrap_or(&app).trim_end_matches(".exe");
    let mut pids =
        rt.block_on(crate::audio_mixer::audible_apps()).into_iter().filter(|(exe, pid)| *pid != 0 && exe.eq_ignore_ascii_case(name)).map(|(_, pid)| pid);
    let pid = pids.next().filter(|_| pids.next().is_none()).ok_or(ISOLATE)?;
    let (tx, audio) = mpsc::sync_channel(200);
    // SAFETY: the handle only tests whether this exact process is still alive.
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.map_err(|_| ISOLATE)?;
    let stream = Stream { wanted: track.clone(), process, audio };
    std::thread::Builder::new()
        .name("jai-song".into())
        .spawn(move || {
            // SAFETY: a new MTA on a private thread. All interfaces drop before uninitialisation.
            unsafe {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() {
                    let _ = capture(pid, tx);
                    CoUninitialize();
                }
            }
        })
        .map_err(|_| ISOLATE)?;
    Ok(stream)
}
