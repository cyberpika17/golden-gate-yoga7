//! The laptop's built-in camera lent to the guest (`--camera`,
//! `stela_drivers::usb::camera`): the host's end, claimed when the
//! controllers start and served with them, and the exchange with the
//! guest's end on its USB hub (`stela_soc::usb::camera`). The two meet under
//! the devices' lock, which moves packets only; the controller is reached
//! outside it, in the loader's root. The log says when the camera starts and
//! stops, and counts packets; it never holds a picture.
use super::{host, parallel, storage::RestoreRoot};
use crate::output;
use stela_drivers::{
    bus::dma::RegionAllocator,
    usb::{
        camera::{Camera, Counters, ENABLED, describe},
        xhci,
    },
};
use stela_soc::usb::camera::Camera as Guest;

/// The least time between two exchanges: four microframes.
const TURN_US: u64 = 500;
/// How long a stop waits for the host drivers' lock.
const STOP_US: u64 = 2_000_000;

pub(super) struct HostCamera {
    camera: Camera,
    turned: u64,
    streaming: bool,
    plugged: Option<u64>,
    started: Counters,
}

impl HostCamera {
    /// Claim the camera on `hosts`, in the loader's root.
    pub(super) fn claim(hosts: &mut [xhci::Host]) -> Option<Self> {
        if !ENABLED.load(core::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let camera = match Camera::claim(hosts) {
            Some(Ok(camera)) => camera,
            Some(Err(error)) => {
                output::arguments(format_args!("CAMERA not started: {error}\n"));
                return None;
            }
            None => {
                output::arguments(format_args!(
                    "CAMERA not found: is its privacy switch on, or its port off?\n"
                ));
                return None;
            }
        };
        output::arguments(format_args!("CAMERA {} for macOS\n", describe(&camera)));
        Some(Self {
            plugged: camera.plugged(),
            camera,
            turned: 0,
            streaming: false,
            started: Counters::default(),
        })
    }

    /// The guest's end, to be cabled to its hub.
    pub(super) fn guest(&self) -> Option<Guest> {
        Some(Guest::new(self.camera.device(), self.camera.plugged()?))
    }

    /// One turn, at most every [`TURN_US`].
    pub(super) fn serve(
        &mut self,
        hosts: &mut [xhci::Host],
        dma: &mut RegionAllocator,
        root: u64,
        devices: &parallel::Board,
    ) {
        let now = host::fresh_counter() / (host::COUNTER_HZ / 1_000_000);
        if now.wrapping_sub(self.turned) < TURN_US {
            return;
        }
        self.turned = now;
        let camera = &mut self.camera;
        let cabled = devices.with(|devices| {
            devices
                .usb_camera()
                .map(|guest| guest.exchange(camera, now))
                .is_some()
        });
        if !cabled || !camera.due(now) {
            return;
        }
        {
            // SAFETY: as for the controllers' polls (`usb::HostUsb::poll`).
            let Some(_root) = (unsafe { RestoreRoot::try_enter(root) }) else {
                return;
            };
            camera.service(hosts, now, dma);
        }
        if camera.has_output() {
            devices.serve(|devices| {
                if let Some(guest) = devices.usb_camera() {
                    guest.exchange(camera, now);
                }
            });
        }
        self.log();
    }

    fn log(&mut self) {
        let counters = self.camera.counters();
        let streaming = self.camera.streaming();
        if streaming != self.streaming {
            self.streaming = streaming;
            if streaming {
                self.started = counters;
                output::arguments(format_args!("CAMERA stream started\n"));
            } else {
                output::arguments(format_args!(
                    "CAMERA stream stopped: packets={} lost={} overruns={}\n",
                    counters.packets - self.started.packets,
                    counters.lost - self.started.lost,
                    counters.overruns - self.started.overruns,
                ));
            }
        }
        let plugged = self.camera.plugged();
        if plugged != self.plugged {
            self.plugged = plugged;
            output::arguments(format_args!(
                "CAMERA {}: recoveries={}\n",
                if plugged.is_some() {
                    "plugged in again"
                } else {
                    "gone"
                },
                counters.recoveries
            ));
        }
    }

    /// Put the camera out before the PC restarts or turns off.
    pub(super) fn stop(&mut self, dma: &mut RegionAllocator, root: u64) {
        // SAFETY: as in `serve`; the caller stops the guest for good.
        let stopped = match unsafe { RestoreRoot::enter_within(root, STOP_US) } {
            Some(_root) => self.camera.stop(dma),
            None => false,
        };
        if !stopped {
            output::arguments(format_args!("CAMERA could not be stopped\n"));
        }
    }
}
