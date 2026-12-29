//! The adapters there are, for the network's flyout. It only asks Windows what it knows: nothing is sent anywhere, and
//! nothing is changed. Names of Wi-Fi networks aren't asked for, as Windows wants access to the location for them.

use quartz_core::{
    load::{Traffic, rates},
    network::{Adapter, Kind, Reading},
};
use std::{
    net::Ipv4Addr,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
use windows::{
    Networking::Connectivity::NetworkInformation,
    Win32::{
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Networking::WinSock::{AF_INET, SOCKADDR_IN, SOCKET_ADDRESS},
    },
    core::GUID,
};

/// Reads every so often on a thread of its own, until it's dropped.
pub struct Watch(#[allow(dead_code)] Sender<()>);

impl Watch {
    pub fn start<T: 'static>(
        every: Duration,
        mut read: impl FnMut() -> T + Send + 'static,
        send: impl Fn(T) + Send + 'static,
    ) -> Self {
        let (stop, stopped) = mpsc::channel();
        thread::spawn(move || {
            loop {
                send(read());
                if stopped.recv_timeout(every) != Err(RecvTimeoutError::Timeout) {
                    break;
                }
            }
        });
        Self(stop)
    }
}

/// What the rates are counted from.
#[derive(Default)]
pub struct Reader(Option<(Traffic, Instant)>);

impl Reader {
    pub fn read(&mut self) -> Reading {
        let mut best = 0;
        // Which way a packet to the internet would go, without sending one.
        let found = unsafe { GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut best) == 0 };
        let adapters = adapters(found.then_some(best));
        let mut reading = Reading {
            adapters,
            ..Reading::default()
        };
        let totals = reading.adapters.iter().find(|one| one.main);
        let Some((received, sent)) = totals.and_then(|main| main.totals) else {
            self.0 = None;
            return reading;
        };
        let now = Traffic {
            interface: best,
            received,
            sent,
        };
        if let Some((before, at)) = self.0.replace((now, Instant::now())) {
            (reading.down, reading.up) = rates(before, now, at.elapsed().as_secs_f64());
        }
        reading
    }
}

fn ipv4(address: &SOCKET_ADDRESS) -> Option<String> {
    let at = address.lpSockaddr;
    if at.is_null() || unsafe { (*at).sa_family } != AF_INET {
        return None;
    }
    let bits = unsafe { (*at.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr };
    Some(Ipv4Addr::from(bits.to_ne_bytes()).to_string())
}

/// The IPv4 addresses of a list that Windows links together.
macro_rules! addresses {
    ($first:expr) => {{
        let mut all = Vec::new();
        let mut next = $first;
        while let Some(one) = unsafe { next.as_ref() } {
            all.extend(ipv4(&one.Address));
            next = one.Next;
        }
        all
    }};
}

/// The one that's `best`, and the others that are up and have an address.
fn adapters(best: Option<u32>) -> Vec<Adapter> {
    const AF_UNSPEC: u32 = 0;
    const TOO_SMALL: u32 = 111;
    const LOOPBACK: u32 = 24;
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut size = 16 * 1024u32;
    // Of `u64`, for Windows' structures to be aligned.
    let mut room = Vec::<u64>::new();
    // One can come up between asking how much there is and asking for it.
    for _ in 0..4 {
        room.resize(size.div_ceil(8) as usize, 0);
        let into = room.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        match unsafe { GetAdaptersAddresses(AF_UNSPEC, flags, None, Some(into), &mut size) } {
            0 => break,
            TOO_SMALL => {}
            _ => return Vec::new(),
        }
        room.clear();
    }
    let mut all = Vec::new();
    let mut next = room.first().map_or(std::ptr::null(), |first| {
        std::ptr::from_ref(first).cast::<IP_ADAPTER_ADDRESSES_LH>()
    });
    while let Some(one) = unsafe { next.as_ref() } {
        next = one.Next;
        let index = unsafe { one.Anonymous1.Anonymous.IfIndex };
        let main = best == Some(index);
        let ipv4 = addresses!(one.FirstUnicastAddress);
        if !main && (one.OperStatus != IfOperStatusUp || one.IfType == LOOPBACK || ipv4.is_empty())
        {
            continue;
        }
        let kind = match one.IfType {
            IF_TYPE_ETHERNET_CSMACD => Kind::Wired,
            IF_TYPE_IEEE80211 => Kind::Wireless,
            IF_TYPE_TUNNEL | IF_TYPE_PROP_VIRTUAL | IF_TYPE_PPP => Kind::Vpn,
            243 | 244 => Kind::Mobile,
            _ => Kind::Other,
        };
        let known = |speed: u64| (speed != u64::MAX && speed > 0).then_some(speed);
        let link = known(one.ReceiveLinkSpeed).zip(known(one.TransmitLinkSpeed));
        let totals = main.then(|| {
            let mut row = MIB_IF_ROW2 {
                InterfaceIndex: index,
                ..Default::default()
            };
            let read = unsafe { GetIfEntry2(&mut row) }.is_ok();
            read.then_some((row.InOctets, row.OutOctets))
        });
        let id = unsafe { one.AdapterName.to_string() }.unwrap_or_default();
        all.push(Adapter {
            name: unsafe { one.FriendlyName.to_string() }.unwrap_or_default(),
            kind,
            main,
            ipv4,
            gateway: addresses!(one.FirstGatewayAddress),
            dns: addresses!(one.FirstDnsServerAddress),
            link,
            totals: totals.flatten(),
            bars: (kind == Kind::Wireless).then(|| bars(&id)).flatten(),
        });
    }
    all
}

/// How strong the Wi-Fi of this adapter is, which Windows tells without the name of the network.
fn bars(adapter: &str) -> Option<u8> {
    let id = GUID::try_from(adapter.trim_matches(['{', '}'])).ok()?;
    let found = NetworkInformation::GetConnectionProfiles().ok()?;
    let profile = found.into_iter().find(|profile| {
        let of = profile
            .NetworkAdapter()
            .and_then(|adapter| adapter.NetworkAdapterId());
        of.is_ok_and(|of| of == id)
    })?;
    profile.GetSignalBars().ok()?.Value().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing of what's found is printed, as it says where this PC is.
    #[test]
    fn reads_this_pcs_adapters() {
        let mut reader = Reader::default();
        reader.read();
        thread::sleep(Duration::from_millis(200));
        let reading = reader.read();
        assert!(reading.down >= 0.0 && reading.up >= 0.0);
        let main: Vec<_> = reading.adapters.iter().filter(|one| one.main).collect();
        assert!(main.len() <= 1);
        for one in &reading.adapters {
            assert!(!one.name.is_empty(), "an adapter without a name");
            assert!(one.main || !one.ipv4.is_empty());
            assert!(one.ipv4.iter().all(|a| a.parse::<Ipv4Addr>().is_ok()));
        }
        if let Some(main) = main.first() {
            assert!(!main.ipv4.is_empty() && main.totals.is_some());
        }
    }

    #[test]
    fn a_watch_reads_until_it_goes() {
        let (tx, rx) = mpsc::channel();
        let watch = Watch::start(Duration::from_millis(5), Reading::default, move |r| {
            _ = tx.send(r);
        });
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
        drop(watch);
        // The thread ends, which drops the other end.
        while rx.recv_timeout(Duration::from_secs(5)).is_ok() {}
        assert_eq!(rx.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }
}
