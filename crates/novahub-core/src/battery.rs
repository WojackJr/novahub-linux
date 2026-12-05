use std::time::Instant;

use crate::model::BatteryRaw;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryStatus {
    Disconnected,
    Unknown,
    Unsupported,
    Wired,
    Valid,
    Error,
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BatteryLevel {
    Empty = 0,
    Low = 1,
    Medium = 2,
    Full = 3,
}

impl BatteryLevel {
    pub fn from_raw(level: u8) -> Option<Self> {
        match level {
            0 => Some(Self::Empty),
            1 => Some(Self::Low),
            2 => Some(Self::Medium),
            3 => Some(Self::Full),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatteryReading {
    pub status: BatteryStatus,
    /// Original Portuguese label, kept for report/parity. The UI localizes by status.
    pub label: String,
    pub attempt_at: Option<Instant>,
    pub valid_at: Option<Instant>,
    pub return_code: Option<u32>,
    pub raw_type: Option<u8>,
    pub raw_level: Option<u8>,
}

impl BatteryReading {
    pub fn disconnected() -> Self {
        Self {
            status: BatteryStatus::Disconnected,
            label: "Controle desconectado".into(),
            attempt_at: None,
            valid_at: None,
            return_code: None,
            raw_type: None,
            raw_level: None,
        }
    }

    pub fn has_level(&self) -> bool {
        self.status == BatteryStatus::Valid
    }

    pub fn level(&self) -> Option<BatteryLevel> {
        if self.has_level() {
            self.raw_level.and_then(BatteryLevel::from_raw)
        } else {
            None
        }
    }

    pub fn with_status(mut self, status: BatteryStatus) -> Self {
        self.status = status;
        self
    }
}

pub struct BatteryDecoder;

impl BatteryDecoder {
    pub const XINPUT_DISCONNECTED: u32 = 1167;
    pub const XINPUT_MISSING_API: u32 = 0xE000_0001;

    pub fn decode(result: u32, raw: BatteryRaw, now: Instant) -> BatteryReading {
        match result {
            Self::XINPUT_DISCONNECTED => BatteryReading {
                attempt_at: Some(now),
                return_code: Some(result),
                ..BatteryReading::disconnected()
            },
            Self::XINPUT_MISSING_API => BatteryReading {
                status: BatteryStatus::Unsupported,
                label: "Consulta indisponível nesta API".into(),
                attempt_at: Some(now),
                valid_at: None,
                return_code: Some(result),
                raw_type: None,
                raw_level: None,
            },
            0 => {
                if let Some(level) = BatteryLevel::from_raw(raw.level) {
                    const LABELS: [&str; 4] = ["Vazia", "Baixa", "Média", "Cheia"];
                    return BatteryReading {
                        status: BatteryStatus::Valid,
                        label: LABELS[level.index()].into(),
                        attempt_at: Some(now),
                        valid_at: Some(now),
                        return_code: Some(result),
                        raw_type: Some(raw.kind),
                        raw_level: Some(raw.level),
                    };
                }
                let (status, label) = match raw.kind {
                    0 => (
                        BatteryStatus::Disconnected,
                        "API de bateria informa desconectado",
                    ),
                    1 => (BatteryStatus::Wired, "Nível não informado (WIRED)"),
                    _ => (BatteryStatus::Unknown, "Bateria desconhecida"),
                };
                BatteryReading {
                    status,
                    label: label.into(),
                    attempt_at: Some(now),
                    valid_at: None,
                    return_code: Some(result),
                    raw_type: Some(raw.kind),
                    raw_level: Some(raw.level),
                }
            }
            _ => BatteryReading {
                status: BatteryStatus::Error,
                label: "Não foi possível atualizar a bateria".into(),
                attempt_at: Some(now),
                valid_at: None,
                return_code: Some(result),
                raw_type: None,
                raw_level: None,
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NovaLiteDs4BatteryEstimate {
    pub percent_for_category: u32,
    pub label: String,
    pub low_battery_warning: bool,
    pub is_calibrated_point: bool,
}

pub struct NovaLiteDs4BatteryDecoder;

impl NovaLiteDs4BatteryDecoder {
    pub fn decode(step: i32) -> NovaLiteDs4BatteryEstimate {
        let step = step.clamp(0, 10);
        let percent = if step < 10 { step * 10 + 5 } else { 100 };
        match step {
            0 => NovaLiteDs4BatteryEstimate {
                percent_for_category: percent as u32,
                label: "Crítica • cerca de 5%".into(),
                low_battery_warning: true,
                is_calibrated_point: false,
            },
            1 => NovaLiteDs4BatteryEstimate {
                percent_for_category: percent as u32,
                label: "Baixa • cerca de 15%".into(),
                low_battery_warning: true,
                is_calibrated_point: true,
            },
            2 => NovaLiteDs4BatteryEstimate {
                percent_for_category: percent as u32,
                label: "Cerca de 25% • alerta físico pode começar antes".into(),
                low_battery_warning: false,
                is_calibrated_point: true,
            },
            _ => NovaLiteDs4BatteryEstimate {
                percent_for_category: percent as u32,
                label: format!("Cerca de {percent}% • estimativa DS4"),
                low_battery_warning: false,
                is_calibrated_point: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_is_preserved_without_percentage() {
        let now = Instant::now();
        for level in 0..4u8 {
            let reading = BatteryDecoder::decode(0, BatteryRaw { kind: 3, level }, now);
            assert_eq!(reading.level(), BatteryLevel::from_raw(level));
            assert_eq!(reading.status, BatteryStatus::Valid);
        }
    }

    #[test]
    fn wired_full_stays_valid() {
        let now = Instant::now();
        let reading = BatteryDecoder::decode(0, BatteryRaw { kind: 1, level: 3 }, now);
        assert_eq!(reading.level(), Some(BatteryLevel::Full));
        assert_eq!(reading.status, BatteryStatus::Valid);
    }

    #[test]
    fn stale_reading_has_no_level() {
        let now = Instant::now();
        let reading =
            BatteryDecoder::decode(0, BatteryRaw { kind: 3, level: 2 }, now).with_status(BatteryStatus::Stale);
        assert_eq!(reading.level(), None);
    }

    #[test]
    fn unknown_type_does_not_discard_level() {
        let now = Instant::now();
        assert_eq!(
            BatteryDecoder::decode(0, BatteryRaw { kind: 255, level: 3 }, now).status,
            BatteryStatus::Valid
        );
    }

    #[test]
    fn out_of_contract_value_has_no_level() {
        let now = Instant::now();
        let reading = BatteryDecoder::decode(0, BatteryRaw { kind: 2, level: 9 }, now);
        assert_eq!(reading.status, BatteryStatus::Unknown);
        assert_eq!(reading.level(), None);
    }

    #[test]
    fn error_does_not_reuse_bytes() {
        let now = Instant::now();
        let reading = BatteryDecoder::decode(5, BatteryRaw { kind: 2, level: 3 }, now);
        assert_eq!(reading.raw_level, None);
    }

    #[test]
    fn missing_api_is_not_unknown() {
        let now = Instant::now();
        let reading = BatteryDecoder::decode(BatteryDecoder::XINPUT_MISSING_API, BatteryRaw::default(), now);
        assert_eq!(reading.status, BatteryStatus::Unsupported);
    }

    #[test]
    fn disconnect_has_no_valid_reading() {
        let now = Instant::now();
        let reading = BatteryDecoder::decode(BatteryDecoder::XINPUT_DISCONNECTED, BatteryRaw::default(), now);
        assert_eq!(reading.valid_at, None);
    }

    #[test]
    fn ds4_estimates_are_calibrated_only_where_known() {
        let warning = NovaLiteDs4BatteryDecoder::decode(2);
        assert!(!warning.low_battery_warning && warning.is_calibrated_point);
        assert_eq!(warning.percent_for_category, 25);
        let low = NovaLiteDs4BatteryDecoder::decode(1);
        assert!(low.low_battery_warning && low.is_calibrated_point);
        assert_eq!(low.percent_for_category, 15);
        let uncalibrated = NovaLiteDs4BatteryDecoder::decode(3);
        assert!(!uncalibrated.low_battery_warning && !uncalibrated.is_calibrated_point);
        assert_eq!(uncalibrated.percent_for_category, 35);
    }
}
