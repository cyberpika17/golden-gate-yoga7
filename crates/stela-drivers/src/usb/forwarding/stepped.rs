// SPDX-License-Identifier: GPL-2.0-only
//! The forwarding operations whose control transfer the device may answer
//! late, in steps: each `begin_*` starts one and [`Device::step`] looks at
//! it without waiting, for an owner served between a guest's slices. Their
//! checks, order and failures are those of `configure` and `set_interface`:
//! a host that knows no more of the device's state fences the owner, which
//! only [`Device::begin_park`] opens again.
use super::*;

/// A control transfer under way and what its success changes.
pub struct Step {
    operation: xhci::Operation,
    then: Then,
}

impl Step {
    /// Whether the transfer failed and its endpoint is still being
    /// recovered: the device takes no other work until the step ends.
    pub fn recovering(&self) -> bool {
        self.operation.recovering()
    }
}

enum Then {
    Nothing,
    Configured {
        value: u8,
        settings: Vec<(u8, u8)>,
        endpoints: Vec<Endpoint>,
    },
    Interface {
        settings: Vec<(u8, u8)>,
        endpoints: Vec<Endpoint>,
    },
}

impl Device {
    fn start(&mut self, request: [u8; 8], out: &[u8], then: Then) -> Result<Step, BlockError> {
        let operation = self
            .controller
            .borrow_mut()
            .device(self.physical.id)?
            .start_control(request, out)?;
        Ok(Step { operation, then })
    }

    /// The settings of each interface, `(number, alternate)`.
    pub fn settings(&self) -> &[(u8, u8)] {
        &self.settings
    }

    /// The endpoints of the active settings.
    pub fn endpoints(&self) -> Vec<Endpoint> {
        self.pipes.values().map(|pipe| pipe.endpoint).collect()
    }

    /// Start [`Self::control`].
    pub fn begin_control(&mut self, request: [u8; 8], out: &[u8]) -> Result<Step, BlockError> {
        self.admit_control(request, out)?;
        self.start(request, out, Then::Nothing)
    }

    /// Start [`Self::clear_halt`].
    pub fn begin_clear_halt(&mut self, address: u8) -> Result<Step, BlockError> {
        self.ready()?;
        let pipe = self
            .pipes
            .get(&address)
            .ok_or(BlockError::Unsupported("inactive USB endpoint"))?;
        if pipe.pending.is_some() || pipe.endpoint.kind() == 1 {
            return Err(BlockError::Unsupported(
                "halt clear requires idle non-isochronous endpoint",
            ));
        }
        let operation = self
            .controller
            .borrow_mut()
            .device(self.physical.id)?
            .start_clear(&pipe.endpoint)?;
        Ok(Step {
            operation,
            then: Then::Nothing,
        })
    }

    /// Start [`Self::configure`]: every endpoint is retired, which the
    /// controller acknowledges in microseconds, before the request goes out.
    pub fn begin_configure(
        &mut self,
        value: u8,
        dma: &mut dyn DmaAllocator,
    ) -> Result<Step, BlockError> {
        self.ready()?;
        let (settings, endpoints) = self.configuration_plan(value)?;
        self.allocate_buffers(&endpoints, dma)?;
        let addresses: Vec<_> = self.pipes.keys().copied().collect();
        self.retire(&addresses)?;
        let request = crate::usb::descriptor::setup(
            0,
            crate::usb::descriptor::SET_CONFIGURATION,
            u16::from(value),
            0,
            0,
        );
        self.start(
            request,
            &[],
            Then::Configured {
                value,
                settings,
                endpoints,
            },
        )
        .inspect_err(|_| self.fenced = true)
    }

    /// Start [`Self::set_interface`]: the interface's old endpoints are
    /// retired before the request goes out. A device that refuses the
    /// request fences the owner, single alternate or not.
    pub fn begin_set_interface(
        &mut self,
        number: u8,
        alternate: u8,
        dma: &mut dyn DmaAllocator,
    ) -> Result<Step, BlockError> {
        self.ready()?;
        let plan = self.interface_plan(number, alternate)?;
        self.allocate_buffers(&plan.endpoints, dma)?;
        self.retire(&plan.retired)?;
        let request = crate::usb::descriptor::setup(
            1,
            crate::usb::descriptor::SET_INTERFACE,
            u16::from(alternate),
            u16::from(number),
            0,
        );
        self.start(
            request,
            &[],
            Then::Interface {
                settings: plan.settings,
                endpoints: plan.endpoints,
            },
        )
        .inspect_err(|_| self.fenced = true)
    }

    /// The step's result once the device answered, a control transfer's IN
    /// data or else empty; never waits for the device.
    pub fn step(
        &mut self,
        step: &mut Step,
        dma: &mut dyn DmaAllocator,
    ) -> Option<Result<Vec<u8>, BlockError>> {
        let result = match self.controller.borrow_mut().device(self.physical.id) {
            Ok(mut device) => device.poll(&mut step.operation)?,
            Err(error) => Err(error),
        };
        Some(self.conclude(result, core::mem::replace(&mut step.then, Then::Nothing), dma))
    }

    fn conclude(
        &mut self,
        result: Result<Vec<u8>, BlockError>,
        then: Then,
        dma: &mut dyn DmaAllocator,
    ) -> Result<Vec<u8>, BlockError> {
        if result.is_err() && !matches!(then, Then::Nothing) {
            self.fenced = true;
        }
        let data = result?;
        match then {
            Then::Nothing => return Ok(data),
            Then::Configured {
                value,
                settings,
                endpoints,
            } => {
                self.configuration = value;
                self.settings = settings;
                self.install(&endpoints, dma)?;
            }
            Then::Interface {
                settings,
                endpoints,
            } => {
                self.settings = settings;
                self.install(&endpoints, dma)?;
            }
        }
        Ok(data)
    }

    /// Give up a step: its transfer is cancelled on the host side, and the
    /// owner is fenced when the device may have taken a state change.
    pub fn abandon(&mut self, mut step: Step) {
        loop {
            let done = match self.controller.borrow_mut().device(self.physical.id) {
                Ok(mut device) => device.abort(&mut step.operation).is_some(),
                Err(_) => true,
            };
            if done {
                break;
            }
            core::hint::spin_loop();
        }
        if !matches!(step.then, Then::Nothing) {
            self.fenced = true;
        }
    }

    /// Start bringing the device back to its unconfigured state, in which it
    /// streams nothing, from whatever state a failure left it in; its success
    /// opens a fenced owner again. An endpoint the controller did not retire
    /// refuses it: [`Self::cut`] is then what stops the device.
    pub fn begin_park(&mut self) -> Result<Step, BlockError> {
        self.validate_identity()?;
        self.fenced = false;
        let addresses: Vec<u8> = self.pipes.keys().copied().collect();
        self.retire(&addresses)
            .and_then(|()| {
                self.completed.clear();
                self.start(
                    crate::usb::descriptor::setup(
                        0,
                        crate::usb::descriptor::SET_CONFIGURATION,
                        0,
                        0,
                        0,
                    ),
                    &[],
                    Then::Configured {
                        value: 0,
                        settings: Vec::new(),
                        endpoints: Vec::new(),
                    },
                )
            })
            .inspect_err(|_| self.fenced = true)
    }

    /// [`Self::begin_park`] to its end, for `micros` at most.
    pub fn park(&mut self, micros: u64, dma: &mut dyn DmaAllocator) -> Result<(), BlockError> {
        let deadline = self
            .controller
            .borrow()
            .clock
            .try_deadline(micros)
            .map_err(|_| BlockError::Unsupported("USB park clock unavailable"))?;
        let mut step = self.begin_park()?;
        loop {
            if let Some(result) = self.step(&mut step, dma) {
                return result.map(|_| ());
            }
            if deadline.passed() {
                self.abandon(step);
                return Err(BlockError::Timeout);
            }
            core::hint::spin_loop();
        }
    }

    /// Cut a device on a root port off the bus at once, asking neither it
    /// nor the command ring; one already gone counts as cut. The owner is
    /// fenced for good: the topology finds the device anew.
    pub fn cut(&mut self) -> Result<(), BlockError> {
        self.fenced = true;
        if !self.present() {
            return Ok(());
        }
        self.controller
            .borrow_mut()
            .device(self.physical.id)?
            .disable_root()
    }
}
