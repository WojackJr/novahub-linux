use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::battery::{BatteryDecoder, BatteryReading, BatteryStatus};
use crate::model::{BatteryRaw, Capabilities, InputState};

pub const SLOT_COUNT: usize = 4;
pub type SessionId = u64;

/// Platform boundary. The original used XInput; the Linux port implements this
/// with SDL2 game controllers (and later hidraw for vendor modes).
pub trait ControllerApi {
    /// Returns `(return_code, state)`. `0` means a valid sample.
    fn read(&mut self, slot: u32) -> (u32, Option<InputState>);
    fn battery(&mut self, slot: u32) -> (u32, BatteryRaw);
    fn capabilities(&mut self, slot: u32) -> (u32, Capabilities);
    fn vibrate(&mut self, slot: u32, left: u16, right: u16) -> u32;
}

#[derive(Clone, Debug)]
pub struct SlotSnapshot {
    pub slot: u32,
    pub session: Option<SessionId>,
    pub return_code: u32,
    pub input: Option<InputState>,
    pub sample_at: Instant,
    pub battery: BatteryReading,
    pub capabilities: Option<Capabilities>,
    pub capabilities_code: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Observation {
    pub at: Instant,
    pub kind: &'static str,
    pub slot: u32,
    pub session: Option<SessionId>,
    pub detail: String,
}

pub struct ControllerMonitor {
    api: Box<dyn ControllerApi>,
    slots: [SlotSnapshot; SLOT_COUNT],
    next_read: [Option<Instant>; SLOT_COUNT],
    next_battery: [Option<Instant>; SLOT_COUNT],
    events: VecDeque<Observation>,
    rumble: Option<(u32, SessionId)>,
    continuous: bool,
    motor_deadline: Option<Instant>,
    next_session: SessionId,
    disposed: bool,
}

impl ControllerMonitor {
    pub fn new(api: Box<dyn ControllerApi>) -> Self {
        let now = Instant::now();
        let slots = std::array::from_fn(|index| SlotSnapshot {
            slot: index as u32,
            session: None,
            return_code: BatteryDecoder::XINPUT_DISCONNECTED,
            input: None,
            sample_at: now,
            battery: BatteryReading::disconnected(),
            capabilities: None,
            capabilities_code: None,
        });
        Self {
            api,
            slots,
            next_read: [None; SLOT_COUNT],
            next_battery: [None; SLOT_COUNT],
            events: VecDeque::new(),
            rumble: None,
            continuous: false,
            motor_deadline: None,
            next_session: 1,
            disposed: false,
        }
    }

    pub fn continuous_vibration(&self) -> bool {
        self.continuous
    }

    pub fn vibration_active(&self) -> bool {
        self.rumble.is_some()
    }

    pub fn snapshot(&self) -> [SlotSnapshot; SLOT_COUNT] {
        let now = Instant::now();
        std::array::from_fn(|index| {
            let mut slot = self.slots[index].clone();
            if let Some(valid_at) = slot.battery.valid_at {
                if slot.battery.has_level() && now.duration_since(valid_at) > Duration::from_secs(120) {
                    slot.battery.status = BatteryStatus::Stale;
                    slot.battery.label = "Leitura de bateria antiga".into();
                }
            }
            slot
        })
    }

    pub fn observations(&self) -> &VecDeque<Observation> {
        &self.events
    }

    fn log(&mut self, at: Instant, kind: &'static str, slot: u32, session: Option<SessionId>, detail: String) {
        self.events.push_back(Observation {
            at,
            kind,
            slot,
            session,
            detail,
        });
        while self.events.len() > 2000 {
            self.events.pop_front();
        }
    }

    pub fn poll(&mut self, now: Instant) {
        if self.disposed {
            return;
        }
        for slot_index in 0..SLOT_COUNT {
            if let Some(next) = self.next_read[slot_index] {
                if now < next {
                    continue;
                }
            }
            let previous = self.slots[slot_index].clone();
            let slot = slot_index as u32;
            let (code, state) = self.api.read(slot);
            if code != 0 {
                if previous.input.is_some() {
                    self.stop_core(now);
                    self.log(
                        now,
                        "session-ended",
                        slot,
                        previous.session,
                        format!("read: {code}"),
                    );
                } else if previous.return_code != code {
                    self.log(now, "read-error", slot, None, format!("read: {code}"));
                }
                self.slots[slot_index] = SlotSnapshot {
                    slot,
                    session: None,
                    return_code: code,
                    input: None,
                    sample_at: now,
                    battery: if code == BatteryDecoder::XINPUT_DISCONNECTED {
                        BatteryReading::disconnected()
                    } else {
                        BatteryReading {
                            status: BatteryStatus::Error,
                            label: "Sem comunicação com a API".into(),
                            ..BatteryReading::disconnected()
                        }
                    },
                    capabilities: None,
                    capabilities_code: None,
                };
                self.next_read[slot_index] = Some(now + Duration::from_millis(500));
                continue;
            }

            self.next_read[slot_index] = Some(now);
            let session = previous.session.unwrap_or_else(|| {
                let id = self.next_session;
                self.next_session += 1;
                id
            });
            let mut capabilities = previous.capabilities;
            let mut capabilities_code = previous.capabilities_code;
            let mut battery = previous.battery.clone();

            if previous.session.is_none() {
                let (code, caps) = self.api.capabilities(slot);
                capabilities_code = Some(code);
                capabilities = if code == 0 { Some(caps) } else { None };
                self.next_battery[slot_index] = None;
                self.log(
                    now,
                    "session-started",
                    slot,
                    Some(session),
                    "Slot ativo; modelo e conexão não identificados".into(),
                );
            }

            let battery_due = self.next_battery[slot_index].is_none_or(|next| now >= next);
            if battery_due {
                let (battery_code, raw) = self.api.battery(slot);
                battery = BatteryDecoder::decode(battery_code, raw, now);
                if battery.status == BatteryStatus::Error
                    && previous.session == Some(session)
                {
                    battery.valid_at = previous.battery.valid_at;
                }
                self.log(
                    now,
                    "battery-observed",
                    slot,
                    Some(session),
                    format!(
                        "retorno={battery_code}; tipo={}; nível={}; {}",
                        if battery_code == 0 { raw.kind.to_string() } else { "?".into() },
                        if battery_code == 0 { raw.level.to_string() } else { "?".into() },
                        battery.label
                    ),
                );
                self.next_battery[slot_index] = Some(now + Duration::from_secs(5));
            }

            self.slots[slot_index] = SlotSnapshot {
                slot,
                session: Some(session),
                return_code: code,
                input: state,
                sample_at: now,
                battery,
                capabilities,
                capabilities_code,
            };
        }
    }

    pub fn refresh_battery(&mut self, slot: u32) {
        if (slot as usize) < SLOT_COUNT {
            self.next_battery[slot as usize] = None;
        }
    }

    pub fn start_vibration(
        &mut self,
        slot: u32,
        session: SessionId,
        left: f64,
        right: f64,
        duration: Duration,
        continuous: bool,
    ) -> bool {
        if self.disposed || slot as usize >= SLOT_COUNT {
            return false;
        }
        if self.slots[slot as usize].session != Some(session) {
            return false;
        }
        if !left.is_finite()
            || !right.is_finite()
            || duration.is_zero()
            || duration > Duration::from_secs(5)
        {
            return false;
        }
        self.stop_core(Instant::now());
        // Re-read immediately; do not command a slot known to have disappeared.
        if self.api.read(slot).0 != 0 {
            return false;
        }
        let code = self.api.vibrate(
            slot,
            (left.clamp(0.0, 1.0) * u16::MAX as f64) as u16,
            (right.clamp(0.0, 1.0) * u16::MAX as f64) as u16,
        );
        let now = Instant::now();
        self.log(
            now,
            "vibration-command",
            slot,
            Some(session),
            format!(
                "retorno={code}; esquerda={left}; direita={right}; duração={}; resposta física não confirmada",
                if continuous {
                    "contínua".to_string()
                } else {
                    format!("{}s", duration.as_secs_f64())
                }
            ),
        );
        if code != 0 {
            self.api.vibrate(slot, 0, 0);
            return false;
        }
        self.rumble = Some((slot, session));
        self.continuous = continuous;
        self.motor_deadline = if continuous { None } else { Some(now + duration) };
        true
    }

    pub fn stop_vibration(&mut self) {
        if !self.disposed {
            self.stop_core(Instant::now());
        }
    }

    /// Called every frame; enforces the temporary-rumble deadline without UI help.
    pub fn tick(&mut self, now: Instant) {
        if let Some(deadline) = self.motor_deadline {
            if now >= deadline {
                self.stop_core(now);
            }
        }
    }

    fn stop_core(&mut self, now: Instant) {
        self.continuous = false;
        self.motor_deadline = None;
        let Some((slot, session)) = self.rumble.take() else {
            return;
        };
        let code = self.api.vibrate(slot, 0, 0);
        self.log(
            now,
            "vibration-stop",
            slot,
            Some(session),
            format!("retorno={code}"),
        );
    }
}

impl Drop for ControllerMonitor {
    fn drop(&mut self) {
        if !self.disposed {
            self.disposed = true;
            self.stop_core(Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BatteryRaw, InputState};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct FakeState {
        connected: [bool; SLOT_COUNT],
        battery_code: u32,
        commands: Vec<(u32, u16, u16)>,
    }

    #[derive(Clone, Default)]
    struct FakeApi(Rc<RefCell<FakeState>>);

    impl FakeApi {
        fn set_connected(&self, slot: usize, connected: bool) {
            self.0.borrow_mut().connected[slot] = connected;
        }

        fn commands(&self) -> Vec<(u32, u16, u16)> {
            self.0.borrow().commands.clone()
        }
    }

    impl ControllerApi for FakeApi {
        fn read(&mut self, slot: u32) -> (u32, Option<InputState>) {
            if self.0.borrow().connected[slot as usize] {
                (0, Some(InputState::default()))
            } else {
                (BatteryDecoder::XINPUT_DISCONNECTED, None)
            }
        }

        fn battery(&mut self, _slot: u32) -> (u32, BatteryRaw) {
            let state = self.0.borrow();
            (state.battery_code, BatteryRaw { kind: 2, level: 2 })
        }

        fn capabilities(&mut self, _slot: u32) -> (u32, Capabilities) {
            (0, Capabilities::default())
        }

        fn vibrate(&mut self, slot: u32, left: u16, right: u16) -> u32 {
            let mut state = self.0.borrow_mut();
            state.commands.push((slot, left, right));
            if state.connected[slot as usize] {
                0
            } else {
                BatteryDecoder::XINPUT_DISCONNECTED
            }
        }
    }

    #[test]
    fn session_vibration_and_disconnect_behaviour() {
        let now = Instant::now();
        let api = FakeApi::default();
        api.set_connected(0, true);
        api.set_connected(1, true);
        let mut monitor = ControllerMonitor::new(Box::new(api.clone()));
        monitor.poll(now);
        let first = monitor.snapshot()[0].session.expect("session");
        assert!(monitor.snapshot()[0].battery.has_level());
        assert!(monitor.start_vibration(
            0,
            first,
            0.25,
            0.25,
            Duration::from_millis(50),
            true
        ));
        assert!(monitor.continuous_vibration());
        monitor.stop_vibration();
        assert!(!monitor.continuous_vibration());

        assert!(!monitor.start_vibration(
            0,
            first + 999,
            0.2,
            0.2,
            Duration::from_secs(1),
            false
        ));
        assert!(!monitor.start_vibration(
            0,
            first,
            0.2,
            0.2,
            Duration::from_secs(6),
            false
        ));
        assert!(!monitor.start_vibration(
            0,
            first,
            f64::NAN,
            0.2,
            Duration::from_secs(1),
            false
        ));
        assert!(monitor.start_vibration(
            0,
            first,
            0.2,
            0.0,
            Duration::from_millis(50),
            false
        ));
        monitor.tick(now + Duration::from_secs(1));
        assert!(!monitor.vibration_active());
    }

    #[test]
    fn disconnect_stops_motors_and_reconnect_creates_new_session() {
        let now = Instant::now();
        let api = FakeApi::default();
        api.set_connected(0, true);
        let mut monitor = ControllerMonitor::new(Box::new(api.clone()));
        monitor.poll(now);
        let session = monitor.snapshot()[0].session.unwrap();
        assert!(monitor.start_vibration(
            0,
            session,
            0.2,
            0.2,
            Duration::from_secs(2),
            false
        ));

        api.set_connected(0, false);
        monitor.poll(now + Duration::from_secs(1));
        assert!(monitor.snapshot()[0].input.is_none());
        assert!(monitor.snapshot()[0].battery.valid_at.is_none());
        assert!(!monitor.vibration_active());

        api.set_connected(0, true);
        monitor.poll(now + Duration::from_secs(2));
        assert_ne!(monitor.snapshot()[0].session, Some(session));
        assert!(!monitor.start_vibration(
            0,
            session,
            0.2,
            0.2,
            Duration::from_secs(1),
            false
        ));
    }

    #[test]
    fn second_slot_isolates_commands() {
        let now = Instant::now();
        let api = FakeApi::default();
        api.set_connected(0, true);
        api.set_connected(1, true);
        let mut monitor = ControllerMonitor::new(Box::new(api.clone()));
        monitor.poll(now);
        let second = monitor.snapshot()[1].session.unwrap();
        assert!(monitor.start_vibration(1, second, 0.4, 0.3, Duration::from_secs(2), false));
        assert_eq!(api.commands().last().copied().unwrap().0, 1);
        monitor.stop_vibration();
        assert_eq!(api.commands().last().copied(), Some((1, 0, 0)));
    }
}
