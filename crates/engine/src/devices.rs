#[derive(Debug, Default)]
pub struct Devices {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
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
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let name = |dev: cpal::Device| {
        dev.name()
            .map_err(|_| "Nome de dispositivo indisponível".to_owned())
    };
    let inputs = host
        .input_devices()
        .map_err(|_| "Erro ao listar entradas")?
        .map(name)
        .collect::<Result<_, _>>()?;
    let outputs = host
        .output_devices()
        .map_err(|_| "Erro ao listar saídas")?
        .map(name)
        .collect::<Result<_, _>>()?;
    Ok(Devices { inputs, outputs })
}
#[cfg(not(windows))]
pub fn list() -> Result<Devices, String> {
    Err("Dispositivos disponíveis apenas no Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_indices() {
        let d = Devices {
            inputs: vec!["Mic".into()],
            outputs: vec!["USB".into(), "Monitor".into()],
        };
        assert_eq!(
            d.lines().collect::<Vec<_>>(),
            ["Entrada 0: Mic", "Saída 0: USB", "Saída 1: Monitor"]
        );
        assert_eq!(Devices::default().lines().count(), 0);
    }
}
