//! The virtual cable, found in every state: Windows hides a disabled device from the normal
//! lists, and that must not look like "not installed".

/// One audio endpoint as Windows describes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Endpoint {
    pub id: String,
    /// What the user sees and may rename or have translated: "CABLE Input (VB-Audio ...)".
    pub name: String,
    /// Written by the driver, not by the user: "VB-Audio Virtual Cable".
    pub interface: String,
    /// True for the side that plays (where Vozen sends the voice).
    pub playback: bool,
    pub state: State,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum State {
    Active,
    Disabled,
    /// Unplugged, or left behind by a driver that is gone.
    #[default]
    Absent,
}

#[derive(Debug, PartialEq)]
pub enum Cable {
    Missing,
    /// Installed, but one side is turned off in Windows. Ids of what to turn on.
    Disabled(Vec<String>),
    /// Name of the playback side.
    Ready(String),
}

/// VB-Audio also makes Voicemeeter, whose devices are not a plain cable.
fn is_cable(e: &Endpoint) -> bool {
    let side = e.interface.to_lowercase();
    side.contains("vb-audio") && side.contains("cable") && e.state != State::Absent
}

/// The 16-channel input reaches the same cable, so it only counts as the second choice.
fn is_wide(e: &Endpoint) -> bool {
    e.name.to_lowercase().replace(' ', "").contains("16ch")
}

pub fn classify(all: &[Endpoint]) -> Cable {
    let mut inputs: Vec<_> = all.iter().filter(|e| e.playback && is_cable(e)).collect();
    inputs.sort_by_key(|e| (e.state != State::Active, is_wide(e)));
    let Some(input) = inputs.first() else {
        return Cable::Missing;
    };
    // Both sides of one driver share the interface name.
    let ends: Vec<_> = all
        .iter()
        .filter(|e| !e.playback && is_cable(e) && e.interface == input.interface)
        .collect();
    let mut off = Vec::new();
    if input.state == State::Disabled {
        off.push(input.id.clone());
    }
    if !ends.is_empty() && ends.iter().all(|e| e.state == State::Disabled) {
        off.push(ends[0].id.clone());
    }
    if off.is_empty() {
        Cable::Ready(input.name.clone())
    } else {
        Cable::Disabled(off)
    }
}

#[cfg(windows)]
pub use windows_api::{enable, endpoints, watch, Watch};

#[cfg(not(windows))]
pub fn endpoints() -> Result<Vec<Endpoint>, String> {
    Err("Dispositivos disponíveis apenas no Windows".into())
}

#[cfg(windows)]
mod windows_api {
    use super::{classify, Cable, Endpoint, State};
    use std::time::{Duration, Instant};
    use windows::{
        core::{implement, Result as WinResult, PCWSTR, PWSTR},
        Win32::{
            Foundation::PROPERTYKEY,
            Media::Audio::*,
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
                COINIT_MULTITHREADED, STGM_READ,
            },
            UI::Shell::PropertiesSystem::IPropertyStore,
        },
    };
    use windows_core::{interface, IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT};

    const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
        pid: 14,
    };
    const INTERFACE_NAME: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x026e516e_b814_414b_83cd_856d6fef4822),
        pid: 2,
    };

    /// COM for this thread, for as long as the value lives.
    struct Com(bool);
    impl Com {
        fn new() -> Self {
            // SAFETY: balanced by Drop. A thread already in another mode keeps its mode.
            Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: only after a successful CoInitializeEx on this same thread.
                unsafe { CoUninitialize() }
            }
        }
    }

    fn enumerator() -> WinResult<IMMDeviceEnumerator> {
        // SAFETY: standard COM creation, with COM initialized by the caller.
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
    }

    /// Takes the string and frees what Windows allocated.
    unsafe fn owned(text: PWSTR) -> String {
        let copy = unsafe { text.to_string() }.unwrap_or_default();
        unsafe { CoTaskMemFree(Some(text.0 as _)) };
        copy
    }

    fn read(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
        // SAFETY: valid store and key; the returned value frees itself.
        unsafe { store.GetValue(key) }.map_or_else(|_| String::new(), |v| v.to_string())
    }

    fn describe(device: &IMMDevice) -> WinResult<Endpoint> {
        // SAFETY: calls on a live interface, with the strings freed by `owned`.
        unsafe {
            let store = device.OpenPropertyStore(STGM_READ)?;
            Ok(Endpoint {
                id: owned(device.GetId()?),
                name: read(&store, &FRIENDLY_NAME),
                interface: read(&store, &INTERFACE_NAME),
                playback: device.cast::<IMMEndpoint>()?.GetDataFlow()? == eRender,
                state: match device.GetState()? {
                    DEVICE_STATE_ACTIVE => State::Active,
                    DEVICE_STATE_DISABLED => State::Disabled,
                    _ => State::Absent,
                },
            })
        }
    }

    /// Every endpoint that is on or turned off. Unplugged ones are left out.
    pub fn endpoints() -> Result<Vec<Endpoint>, String> {
        let _com = Com::new();
        let list = || -> WinResult<Vec<Endpoint>> {
            // SAFETY: indexes stay below the count the collection reported.
            unsafe {
                let wanted = DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_DISABLED.0);
                let all = enumerator()?.EnumAudioEndpoints(eAll, wanted)?;
                Ok((0..all.GetCount()?)
                    .filter_map(|i| describe(&all.Item(i).ok()?).ok())
                    .collect())
            }
        };
        list().map_err(|e| format!("Não consegui ler os aparelhos de som: {}", e.message()))
    }

    /// What the sound control panel uses to turn a device on or off and to choose the default
    /// one. Windows has it since version 7, but Microsoft does not document it: any failure
    /// here must lead to the manual path. Only the last two methods are called.
    #[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
    unsafe trait IPolicyConfig: IUnknown {
        fn get_mix_format(&self) -> HRESULT;
        fn get_device_format(&self) -> HRESULT;
        fn reset_device_format(&self) -> HRESULT;
        fn set_device_format(&self) -> HRESULT;
        fn get_processing_period(&self) -> HRESULT;
        fn set_processing_period(&self) -> HRESULT;
        fn get_share_mode(&self) -> HRESULT;
        fn set_share_mode(&self) -> HRESULT;
        fn get_property_value(&self) -> HRESULT;
        fn set_property_value(&self) -> HRESULT;
        fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
        fn set_endpoint_visibility(&self, id: PCWSTR, visible: i32) -> HRESULT;
    }
    const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

    type Defaults = [Option<String>; 6];

    fn defaults(devices: &IMMDeviceEnumerator) -> Defaults {
        let one = |flow, role| {
            // SAFETY: plain query; fails when there is no default device.
            unsafe {
                Some(owned(
                    devices
                        .GetDefaultAudioEndpoint(flow, role)
                        .ok()?
                        .GetId()
                        .ok()?,
                ))
            }
        };
        ROLES.map(|(flow, role)| one(flow, role))
    }
    const ROLES: [(EDataFlow, ERole); 6] = [
        (eRender, eConsole),
        (eRender, eMultimedia),
        (eRender, eCommunications),
        (eCapture, eConsole),
        (eCapture, eMultimedia),
        (eCapture, eCommunications),
    ];

    /// Turns on a cable that was turned off, without administrator rights, and leaves the
    /// default devices exactly as they were. `Ok(true)` when a default had to be put back.
    pub fn enable() -> Result<bool, String> {
        let _com = Com::new();
        let Cable::Disabled(ids) = classify(&endpoints()?) else {
            return Ok(false);
        };
        const MANUAL: &str = "O Windows não deixou ativar por aqui.";
        let failed = |e: windows::core::Error| format!("{MANUAL} ({})", e.message());
        let devices = enumerator().map_err(failed)?;
        let before = defaults(&devices);
        // SAFETY: creation checks the interface id; strings outlive the calls.
        let policy: IPolicyConfig =
            unsafe { CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL) }.map_err(failed)?;
        for id in &ids {
            let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
            unsafe { policy.set_endpoint_visibility(PCWSTR(wide.as_ptr()), 1) }
                .ok()
                .map_err(failed)?;
        }
        // Windows may choose the new device as the default a moment later.
        let mut restored = false;
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1500) {
            let now = defaults(&devices);
            for (i, (_, role)) in ROLES.into_iter().enumerate() {
                let Some(old) = before[i].as_ref().filter(|_| before[i] != now[i]) else {
                    continue;
                };
                let wide: Vec<u16> = old.encode_utf16().chain([0]).collect();
                // SAFETY: as above.
                unsafe { policy.set_default_endpoint(PCWSTR(wide.as_ptr()), role) }
                    .ok()
                    .map_err(|e| {
                        format!("Cabo ativado, mas a saída padrão mudou. ({})", e.message())
                    })?;
                restored = true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        match classify(&endpoints()?) {
            Cable::Ready(_) => Ok(restored),
            _ => Err(MANUAL.into()),
        }
    }

    #[implement(IMMNotificationClient)]
    struct Listener(Box<dyn Fn() + Send + Sync>);
    impl IMMNotificationClient_Impl for Listener_Impl {
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> WinResult<()> {
            (self.0)();
            Ok(())
        }
        fn OnDeviceAdded(&self, _: &PCWSTR) -> WinResult<()> {
            (self.0)();
            Ok(())
        }
        fn OnDeviceRemoved(&self, _: &PCWSTR) -> WinResult<()> {
            (self.0)();
            Ok(())
        }
        fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> WinResult<()> {
            if role == eConsole {
                (self.0)();
            }
            Ok(())
        }
        // Sent many times per second while a volume moves: nothing here depends on it.
        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> WinResult<()> {
            Ok(())
        }
    }

    /// Keeps the notifications coming until dropped.
    pub struct Watch {
        devices: IMMDeviceEnumerator,
        client: IMMNotificationClient,
        _com: Com,
    }
    impl Drop for Watch {
        fn drop(&mut self) {
            // SAFETY: the same client registered in `watch`.
            let _ = unsafe {
                self.devices
                    .UnregisterEndpointNotificationCallback(&self.client)
            };
        }
    }

    /// Calls `changed` from a Windows thread when a device appears, goes away, is turned on or
    /// off, or when the default changes. It must return quickly.
    pub fn watch(changed: impl Fn() + Send + Sync + 'static) -> Result<Watch, String> {
        let _com = Com::new();
        let start = || -> WinResult<_> {
            let devices = enumerator()?;
            let client: IMMNotificationClient = Listener(Box::new(changed)).into();
            // SAFETY: both stay alive inside `Watch`.
            unsafe { devices.RegisterEndpointNotificationCallback(&client)? };
            Ok((devices, client))
        };
        let (devices, client) = start().map_err(|e| e.message())?;
        Ok(Watch {
            devices,
            client,
            _com,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(id: &str, name: &str, interface: &str, playback: bool, state: State) -> Endpoint {
        Endpoint {
            id: id.into(),
            name: name.into(),
            interface: interface.into(),
            playback,
            state,
        }
    }
    const VB: &str = "VB-Audio Virtual Cable";
    use State::{Absent, Active, Disabled};

    #[test]
    fn a_disabled_cable_is_not_a_missing_one() {
        let all = [
            end("fone", "Fone (USB)", "USB", true, Active),
            end(
                "16",
                "CABLE In 16ch (VB-Audio Virtual Cable)",
                VB,
                true,
                Disabled,
            ),
            end(
                "in",
                "CABLE Input (VB-Audio Virtual Cable)",
                VB,
                true,
                Disabled,
            ),
            end(
                "out",
                "CABLE Output (VB-Audio Virtual Cable)",
                VB,
                false,
                Active,
            ),
        ];
        assert_eq!(classify(&all), Cable::Disabled(vec!["in".into()]));
        assert_eq!(classify(&all[..1]), Cable::Missing);
        assert_eq!(classify(&[]), Cable::Missing);
    }

    #[test]
    fn renamed_or_translated_still_counts() {
        let all = [end("in", "Cabo do Discord", VB, true, Active)];
        assert_eq!(classify(&all), Cable::Ready("Cabo do Discord".into()));
        // The name alone proves nothing: it can be typed by anyone.
        let fake = [end("x", "CABLE Input", "USB", true, Active)];
        assert_eq!(classify(&fake), Cable::Missing);
        let mixer = [end(
            "v",
            "Voicemeeter Input",
            "VB-Audio Voicemeeter VAIO",
            true,
            Active,
        )];
        assert_eq!(classify(&mixer), Cable::Missing);
        let gone = [end("in", "CABLE Input", VB, true, Absent)];
        assert_eq!(classify(&gone), Cable::Missing);
    }

    #[test]
    fn wide_input_is_the_second_choice() {
        let wide = end("16", "CABLE In 16 Ch", VB, true, Active);
        let mut input = end("in", "CABLE Input", VB, true, Active);
        let both = [wide.clone(), input.clone()];
        assert_eq!(classify(&both), Cable::Ready("CABLE Input".into()));
        input.state = Disabled;
        assert_eq!(
            classify(&[input, wide]),
            Cable::Ready("CABLE In 16 Ch".into())
        );
    }

    #[test]
    fn the_side_others_listen_to_must_be_on_too() {
        let input = end("in", "CABLE Input", VB, true, Active);
        let output = end("out", "CABLE Output", VB, false, Disabled);
        let all = [input, output];
        assert_eq!(classify(&all), Cable::Disabled(vec!["out".into()]));
    }
}
