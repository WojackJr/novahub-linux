/// Physical transport, ordered exactly like the original enum because the
/// verified-signature path relies on the numeric range 3..=4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhysicalConnection {
    #[default]
    Unknown,
    Bluetooth,
    UsbUnresolved,
    UsbCable,
    Dongle24Ghz,
}

impl PhysicalConnection {
    pub fn is_verified_usb(self) -> bool {
        matches!(self, Self::UsbCable | Self::Dongle24Ghz)
    }
}

#[derive(Clone, Debug)]
pub struct TopologyHop {
    pub instance_id: String,
    pub enumerator: Option<String>,
    /// Windows bus GUID as a lowercase string, e.g. `9d7debbc-c85d-11d1-...`.
    pub bus_type: Option<String>,
}

impl TopologyHop {
    pub fn new(instance_id: impl Into<String>, enumerator: impl Into<String>) -> Self {
        Self {
            instance_id: instance_id.into(),
            enumerator: Some(enumerator.into()),
            bus_type: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct VerifiedUsbSignature {
    pub id: String,
    pub connection: PhysicalConnection,
}

#[derive(Clone, Debug)]
pub struct ConnectionAssessment {
    pub connection: PhysicalConnection,
    pub confidence: String,
    pub evidence: String,
    pub verified_signature: Option<String>,
}

pub struct TransportClassifier;

impl TransportClassifier {
    const USB_BUS: &'static str = "9d7debbc-c85d-11d1-9eb4-006008c3a19a";
    const BLUETOOTH_BUS: &'static str = "e0cbf06c-cd8b-4647-bb8a-263b43f0f974";

    pub fn assess(
        chain: &[TopologyHop],
        verified_signature: Option<&VerifiedUsbSignature>,
    ) -> ConnectionAssessment {
        if chain.iter().any(Self::is_bluetooth) {
            return ConnectionAssessment {
                connection: PhysicalConnection::Bluetooth,
                confidence: "alta".into(),
                evidence: "A cadeia PnP contém um enumerador ou barramento Bluetooth informado pelo Windows."
                    .into(),
                verified_signature: None,
            };
        }
        if !chain.iter().any(Self::is_usb) {
            return ConnectionAssessment {
                connection: PhysicalConnection::Unknown,
                confidence: "insuficiente".into(),
                evidence: "A cadeia PnP não contém evidência de barramento Bluetooth ou USB reconhecida."
                    .into(),
                verified_signature: None,
            };
        }
        if let Some(signature) = verified_signature {
            if signature.connection.is_verified_usb() {
                return ConnectionAssessment {
                    connection: signature.connection,
                    confidence: "alta".into(),
                    evidence: "A cadeia PnP é USB e corresponde a uma assinatura do Nova Lite previamente validada no hardware."
                        .into(),
                    verified_signature: Some(signature.id.clone()),
                };
            }
        }
        ConnectionAssessment {
            connection: PhysicalConnection::UsbUnresolved,
            confidence: "alta para o barramento; insuficiente para cabo versus receptor".into(),
            evidence: "O host vê um dispositivo USB. Sem assinatura física validada, isso pode ser cabo ou dongle 2,4 GHz."
                .into(),
            verified_signature: None,
        }
    }

    fn is_bluetooth(hop: &TopologyHop) -> bool {
        if hop
            .bus_type
            .as_deref()
            .is_some_and(|bus| bus.eq_ignore_ascii_case(Self::BLUETOOTH_BUS))
        {
            return true;
        }
        hop.enumerator
            .as_deref()
            .is_some_and(|value| value.to_ascii_uppercase().starts_with("BTH"))
            || hop.instance_id.to_ascii_uppercase().starts_with("BTH")
    }

    fn is_usb(hop: &TopologyHop) -> bool {
        if hop
            .bus_type
            .as_deref()
            .is_some_and(|bus| bus.eq_ignore_ascii_case(Self::USB_BUS))
        {
            return true;
        }
        hop.enumerator
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case("USB"))
            || hop.instance_id.to_ascii_uppercase().starts_with("USB\\")
    }
}

pub struct HidCadenceTransportClassifier;

impl HidCadenceTransportClassifier {
    pub fn assess(interval_count: usize, average_milliseconds: Option<f64>) -> Option<PhysicalConnection> {
        let average = average_milliseconds?;
        if interval_count < 40 || !average.is_finite() || average <= 0.0 {
            return None;
        }
        if average <= 2.0 {
            return Some(PhysicalConnection::UsbCable);
        }
        if average >= 3.0 {
            return Some(PhysicalConnection::Dongle24Ghz);
        }
        None
    }
}

/// Maps a compacted XInput slot to the physical interface index, refusing to
/// guess when the two sets do not describe the same devices.
pub struct XInputInterfaceAssociation;

impl XInputInterfaceAssociation {
    pub fn map_slot_to_interface_index(
        requested_slot: u32,
        active_slots: &[u32],
        physical_interface_indexes: &[i32],
    ) -> Option<i32> {
        let mut slots: Vec<u32> = active_slots.to_vec();
        slots.sort_unstable();
        slots.dedup();
        let mut interfaces: Vec<i32> = physical_interface_indexes.to_vec();
        interfaces.sort_unstable();
        interfaces.dedup();
        if slots.is_empty() || slots.len() != interfaces.len() {
            return None;
        }
        let position = slots.iter().position(|slot| *slot == requested_slot)?;
        interfaces.get(position).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_topology_uses_bus_evidence() {
        let assessment = TransportClassifier::assess(
            &[TopologyHop::new("BTHENUM\\DEV_TEST", "BTHENUM")],
            None,
        );
        assert_eq!(assessment.connection, PhysicalConnection::Bluetooth);
    }

    #[test]
    fn usb_without_signature_does_not_invent_cable_or_dongle() {
        let assessment = TransportClassifier::assess(
            &[TopologyHop::new("USB\\VID_3537&PID_1040", "USB")],
            None,
        );
        assert_eq!(assessment.connection, PhysicalConnection::UsbUnresolved);
    }

    #[test]
    fn verified_signature_can_identify_dongle() {
        let signature = VerifiedUsbSignature {
            id: "nova-lite-dongle-validado".into(),
            connection: PhysicalConnection::Dongle24Ghz,
        };
        let assessment = TransportClassifier::assess(
            &[TopologyHop::new("USB\\VID_3537&PID_1040", "USB")],
            Some(&signature),
        );
        assert_eq!(assessment.connection, PhysicalConnection::Dongle24Ghz);
        assert_eq!(
            assessment.verified_signature.as_deref(),
            Some("nova-lite-dongle-validado")
        );
    }

    #[test]
    fn hid_cadence_distinguishes_usb_from_receiver() {
        assert_eq!(
            HidCadenceTransportClassifier::assess(500, Some(1.01)),
            Some(PhysicalConnection::UsbCable)
        );
        assert_eq!(
            HidCadenceTransportClassifier::assess(150, Some(3.99)),
            Some(PhysicalConnection::Dongle24Ghz)
        );
        assert_eq!(HidCadenceTransportClassifier::assess(39, Some(1.0)), None);
        assert_eq!(HidCadenceTransportClassifier::assess(100, Some(2.5)), None);
    }

    #[test]
    fn compacted_slots_preserve_interface_order() {
        assert_eq!(
            XInputInterfaceAssociation::map_slot_to_interface_index(0, &[0, 1], &[0, 2]),
            Some(0)
        );
        assert_eq!(
            XInputInterfaceAssociation::map_slot_to_interface_index(1, &[0, 1], &[0, 2]),
            Some(2)
        );
        assert_eq!(
            XInputInterfaceAssociation::map_slot_to_interface_index(1, &[0, 1], &[0]),
            None
        );
    }
}
