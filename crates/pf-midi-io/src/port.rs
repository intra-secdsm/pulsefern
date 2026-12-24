//! The system's MIDI ports, behind an interface that tests can imitate.
use midir::{Ignore, MidiInput, MidiOutput};
use std::any::Any;

const CLIENT: &str = "Pulsefern";
/// Stands for a port of our own that other programs can connect to.
pub const VIRTUAL: &str = "Pulsefern (for other programs)";

/// Receives the raw bytes of a port, on a thread of the driver.
pub type InputHandler = Box<dyn FnMut(&[u8]) + Send>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    /// Changes when the device was plugged in again or is another one of the
    /// same name.
    pub id: String,
}

impl From<&str> for Port {
    fn from(name: &str) -> Self {
        Self { name: name.into(), id: name.into() }
    }
}

/// The ports that exist right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ports {
    pub inputs: Vec<Port>,
    pub outputs: Vec<Port>,
}

pub trait Sink: Send {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String>;
}

pub trait Backend: Send + 'static {
    fn scan(&mut self) -> Result<Ports, String>;
    /// The port stays open until the returned value is dropped.
    fn open_input(&mut self, name: &str, handler: InputHandler) -> Result<Box<dyn Any + Send>, String>;
    fn open_output(&mut self, name: &str) -> Result<Box<dyn Sink>, String>;
}

/// Turn a system's port name into one that means the same tomorrow. ALSA
/// appends numbers that depend on the order of plugging in, and puts the
/// device's name in front of port names that already contain it.
pub fn tidy(name: &str) -> String {
    let name = name.trim();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let name = match name.rsplit_once(' ') {
        Some((n, id)) if id.split_once(':').is_some_and(|(a, b)| digits(a) && digits(b)) => n,
        _ => name,
    };
    match name.split_once(':') {
        Some((client, port)) if port.starts_with(client) => port.trim().into(),
        _ => name.into(),
    }
}

/// Tidy names; ports with the same name are numbered.
fn named<P>(ports: Vec<P>, name: impl Fn(&P) -> Option<String>) -> Vec<(String, P)> {
    let mut out: Vec<(String, P)> = vec![];
    for p in ports {
        let Some(raw) = name(&p) else { continue };
        // Our own connections, and the sound server's internal ones. macOS
        // shows only the port's name, so that has to start with ours too.
        if raw.starts_with(CLIENT) || raw.starts_with("PipeWire-") {
            continue;
        }
        let base = tidy(&raw);
        let mut n = base.clone();
        let mut k = 1;
        while out.iter().any(|o| o.0 == n) {
            k += 1;
            n = format!("{base} #{k}");
        }
        out.push((n, p));
    }
    out
}

/// Tells apart two connections of one device. ALSA gives a sound card the
/// same address each time, but its files in /dev are new.
fn identity(id: String) -> String {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        // Each card has four addresses from 16 on; programs start at 128.
        let client = id.split(':').next().and_then(|c| c.parse::<u32>().ok());
        if let Some(c) = client.filter(|c| (16..128).contains(c))
            && let Ok(m) = std::fs::metadata(format!("/dev/snd/controlC{}", (c - 16) / 4))
        {
            return format!("{id} {}", m.ino());
        }
    }
    id
}

/// The real thing.
#[derive(Default)]
pub struct System {
    // Kept open, so that looking for devices does not create new clients.
    scan: Option<(MidiInput, MidiOutput)>,
}

impl System {
    /// On macOS the thread that creates the first client is told about new
    /// devices, so call this on the main thread, which has an event loop.
    pub fn new() -> Self {
        let mut s = Self::default();
        let _ = s.clients();
        s
    }
    fn clients(&mut self) -> Result<&(MidiInput, MidiOutput), String> {
        if self.scan.is_none() {
            let i = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
            let o = MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
            self.scan = Some((i, o));
        }
        self.scan.as_ref().ok_or_else(String::new)
    }
}

struct Connection(midir::MidiOutputConnection);

impl Sink for Connection {
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.0.send(bytes).map_err(|e| e.to_string())
    }
}

const GONE: &str = "The device is not connected.";

impl Backend for System {
    fn scan(&mut self) -> Result<Ports, String> {
        let (i, o) = self.clients()?;
        let mut p = Ports {
            inputs: named(i.ports(), |p| i.port_name(p).ok())
                .into_iter()
                .map(|(name, p)| Port { name, id: identity(p.id()) })
                .collect(),
            outputs: named(o.ports(), |p| o.port_name(p).ok())
                .into_iter()
                .map(|(name, p)| Port { name, id: identity(p.id()) })
                .collect(),
        };
        if cfg!(unix) {
            p.inputs.push(VIRTUAL.into());
            p.outputs.push(VIRTUAL.into());
        }
        Ok(p)
    }

    fn open_input(&mut self, name: &str, mut handler: InputHandler) -> Result<Box<dyn Any + Send>, String> {
        let mut i = MidiInput::new(CLIENT).map_err(|e| e.to_string())?;
        i.ignore(Ignore::SysexAndActiveSense);
        let call = move |_: u64, b: &[u8], _: &mut ()| handler(b);
        #[cfg(unix)]
        if name == VIRTUAL {
            use midir::os::unix::VirtualInput;
            return Ok(Box::new(i.create_virtual("Pulsefern In", call, ()).map_err(|e| e.to_string())?));
        }
        let port = named(i.ports(), |p| i.port_name(p).ok()).into_iter().find(|p| p.0 == name).ok_or(GONE)?.1;
        Ok(Box::new(i.connect(&port, "Input", call, ()).map_err(|e| e.to_string())?))
    }

    fn open_output(&mut self, name: &str) -> Result<Box<dyn Sink>, String> {
        let o = MidiOutput::new(CLIENT).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if name == VIRTUAL {
            use midir::os::unix::VirtualOutput;
            return Ok(Box::new(Connection(o.create_virtual("Pulsefern Out").map_err(|e| e.to_string())?)));
        }
        let port = named(o.ports(), |p| o.port_name(p).ok()).into_iter().find(|p| p.0 == name).ok_or(GONE)?.1;
        Ok(Box::new(Connection(o.connect(&port, "Output").map_err(|e| e.to_string())?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_do_not_depend_on_the_order_of_plugging_in() {
        assert_eq!(tidy("Arturia KeyStep 32:Arturia KeyStep 32 MIDI 1 20:0"), "Arturia KeyStep 32 MIDI 1");
        assert_eq!(tidy("Midi Through:Midi Through Port-0 14:0"), "Midi Through Port-0");
        assert_eq!(tidy("FluidSynth:Synth input 128:0"), "FluidSynth:Synth input");
        assert_eq!(tidy("MIDIIN2 (Launchkey Mini)"), "MIDIIN2 (Launchkey Mini)");
        assert_eq!(tidy("IAC Driver Bus 1"), "IAC Driver Bus 1");
        let names = |n: &[&'static str]| -> Vec<String> {
            named(n.to_vec(), |p| Some(p.to_string())).into_iter().map(|p| p.0).collect()
        };
        assert_eq!(
            names(&["Pad", "Pulsefern:Input 130:0", "Pulsefern Out", "Pad", "PipeWire-System:input 1:0"]),
            ["Pad", "Pad #2"]
        );
    }
}
