//! Native network and connectivity status via WinRT `NetworkInformation`.
//!
//! Honest capability reporting: where Windows does not expose a supported direct
//! toggle API (e.g., VPN tunnel toggling, mobile hotspot hosting without UWP
//! tethering permissions, brightness on external desktop monitors without DDC/CI),
//! VOLATILE opens the corresponding Windows Settings page instead of fabricating
//! fake controls.

use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetworkStatus {
    pub connected: bool,
    pub internet_access: bool,
    pub profile_name: String,
    pub is_metered: bool,
}

/// Queries the current network connectivity snapshot on demand.
pub fn query_network_status() -> NetworkStatus {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        return NetworkStatus::default();
    };
    let level = profile
        .GetNetworkConnectivityLevel()
        .unwrap_or(NetworkConnectivityLevel::None);
    let profile_name = profile
        .ProfileName()
        .map(|s| s.to_string_lossy())
        .unwrap_or_default();
    let connected = level != NetworkConnectivityLevel::None;
    let internet_access = level == NetworkConnectivityLevel::InternetAccess;
    NetworkStatus {
        connected,
        internet_access,
        profile_name,
        is_metered: false,
    }
}
