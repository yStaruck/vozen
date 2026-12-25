#[derive(Debug, Default)]
pub struct Devices {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    /// The microphone Windows uses.
    pub default_input: Option<String>,
    /// Where Windows plays everything else.
    pub default_output: Option<String>,
    pub cable: CableState,
}

/// The virtual cable as the user needs to know it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum CableState {
    #[default]
    Missing,
    /// Installed and turned off in Windows: `cable::enable` turns it on.
    Disabled,
    /// Index in `outputs`.
    Ready(usize),
}

impl Devices {
    pub fn lines(&self) -> impl Iterator<Item = String> + '_ {
        [("Entrada", &self.inputs), ("Saída", &self.outputs)]
            .into_iter()
            .flat_map(|(kind, names)| {
                names
                    .iter()
                    .enumerate()
                    .map(move |(index, name)| format!("{kind} {index}: {name}"))
            })
    }
}

#[cfg(windows)]
pub fn list() -> Result<Devices, String> {
    use crate::cable::Cable;
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let name = |dev: cpal::Device| {
        dev.name()
            .unwrap_or_else(|_| "Nome de dispositivo indisponível".to_owned())
    };
    let inputs = host
        .input_devices()
        .map_err(|_| "Erro ao listar entradas")?
        .map(name)
        .collect();
    let outputs: Vec<String> = host
        .output_devices()
        .map_err(|_| "Erro ao listar saídas")?
        .map(name)
        .collect();
    let cable = match crate::cable::classify(&crate::cable::endpoints()?) {
        Cable::Missing => CableState::Missing,
        Cable::Disabled(_) => CableState::Disabled,
        // The two lists are read one after the other: the name ties them together.
        Cable::Ready(name) => outputs
            .iter()
            .position(|o| *o == name)
            .map_or(CableState::Missing, CableState::Ready),
    };
    let default_output = host.default_output_device().map(name);
    let default_input = host.default_input_device().map(name);
    Ok(Devices {
        inputs,
        outputs,
        default_input,
        default_output,
        cable,
    })
}
#[cfg(not(windows))]
pub fn list() -> Result<Devices, String> {
    Err("Dispositivos disponíveis apenas no Windows".into())
}

#[cfg(any(windows, test))]
pub(crate) fn verify(expected: Option<&String>, actual: Option<String>) -> Result<(), String> {
    if actual.is_some() && expected == actual.as_ref() {
        Ok(())
    } else {
        Err("Dispositivo mudou ou nome indisponível. Liste novamente.".into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_indices() {
        let d = Devices {
            inputs: vec!["Mic".into()],
            outputs: vec!["USB".into(), "Monitor".into()],
            ..Default::default()
        };
        assert_eq!(
            d.lines().collect::<Vec<_>>(),
            ["Entrada 0: Mic", "Saída 0: USB", "Saída 1: Monitor"]
        );
        assert!(verify(d.inputs.first(), Some("USB".into())).is_err());
        assert!(verify(None, None).is_err());
        assert!(verify(d.inputs.first(), Some("Mic".into())).is_ok());
        assert_eq!(Devices::default().lines().count(), 0);
    }
}
