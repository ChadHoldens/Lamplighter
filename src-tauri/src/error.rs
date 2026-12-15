//! Errors the window sees: a short, generic message plus a reference code.
//! The detail behind each one is written to the local log under the same code,
//! so the page never shows raw Azure or CLI output.

use serde::ser::{Serialize, SerializeStruct, Serializer};

use crate::azure::client::AzError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    AzureCliMissing,
    NotSignedIn,
    Forbidden,
    ActionForbidden,
    SettingsForbidden,
    LogsForbidden,
    BadSearch,
    Busy,
    Throttled,
    Network,
    InvalidRequest,
    Storage,
    UpdateCheck,
    UpdateInstall,
    /// Local tab only (`--features local`).
    #[cfg(feature = "local")]
    NoHostsFile,
    #[cfg(feature = "local")]
    TerminalBlocked,
    #[cfg(feature = "local")]
    SshMissing,
    Unexpected,
}

impl ErrorKind {
    fn code(self) -> &'static str {
        match self {
            Self::AzureCliMissing => "azureCliMissing",
            Self::NotSignedIn => "notSignedIn",
            Self::Forbidden => "forbidden",
            Self::ActionForbidden => "actionForbidden",
            Self::SettingsForbidden => "settingsForbidden",
            Self::LogsForbidden => "logsForbidden",
            Self::BadSearch => "badSearch",
            Self::Busy => "busy",
            Self::Throttled => "throttled",
            Self::Network => "network",
            Self::InvalidRequest => "invalidRequest",
            Self::Storage => "storage",
            Self::UpdateCheck => "updateCheck",
            Self::UpdateInstall => "updateInstall",
            #[cfg(feature = "local")]
            Self::NoHostsFile => "noHostsFile",
            #[cfg(feature = "local")]
            Self::TerminalBlocked => "terminalBlocked",
            #[cfg(feature = "local")]
            Self::SshMissing => "sshMissing",
            Self::Unexpected => "unexpected",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::AzureCliMissing => "Lamplighter signs in through the Azure CLI. Install it, run “az login”, then try again.",
            Self::NotSignedIn => "You’re not signed in to this Azure account. Run “az login”, then try again.",
            Self::Forbidden => "Your account can’t read these resources. Ask for Reader access on the subscription.",
            Self::ActionForbidden => "Your account isn’t allowed to change this app. Website Contributor on the app or its resource group is enough.",
            Self::SettingsForbidden => "Your account can’t list this app’s settings. Website Contributor on the app or its resource group is enough. Reader isn’t, because Azure sends the values with the names.",
            Self::LogsForbidden => "Your account can’t read this Application Insights resource’s logs. Reader on it, or on its Log Analytics workspace, is enough.",
            Self::BadSearch => "Application Insights couldn’t run that search. Try a shorter time range or simpler search text.",
            Self::Busy => "Azure is still busy with another change to this app. Try again in a minute.",
            Self::Throttled => "Azure is limiting requests right now. Try again in a minute.",
            Self::Network => "Couldn’t reach Azure. Check your connection and try again.",
            Self::InvalidRequest => "That request isn’t allowed.",
            Self::Storage => "Couldn’t save that on this computer.",
            Self::UpdateCheck => "Couldn’t check for a newer version. Try again later.",
            Self::UpdateInstall => "Couldn’t install the update. Try again later, or download it from the Releases page.",
            #[cfg(feature = "local")]
            Self::NoHostsFile if cfg!(windows) => "Lamplighter reads your servers from %USERPROFILE%\\.ssh\\hosts.conf and couldn’t read it. Check that it’s a text file saved as UTF-8.",
            #[cfg(feature = "local")]
            Self::NoHostsFile => "Lamplighter reads your servers from ~/.ssh/hosts.conf and couldn’t read it. Check that it’s a text file saved as UTF-8.",
            #[cfg(feature = "local")]
            Self::TerminalBlocked if cfg!(windows) => "Couldn’t open the terminal. Choose another one in Lamplighter’s Settings.",
            #[cfg(feature = "local")]
            Self::TerminalBlocked => "Couldn’t open the terminal. Allow Lamplighter to control it in System Settings › Privacy & Security › Automation, or choose another one in Lamplighter’s Settings.",
            #[cfg(feature = "local")]
            Self::SshMissing if cfg!(windows) => "Lamplighter connects with Windows’ OpenSSH Client, which isn’t installed. An administrator can add it in Settings › System › Optional features.",
            #[cfg(feature = "local")]
            Self::SshMissing => "Lamplighter connects with /usr/bin/ssh, which isn’t on this Mac.",
            Self::Unexpected => "Something went wrong while checking Azure.",
        }
    }
}

#[derive(Debug)]
pub struct AppError {
    pub kind: ErrorKind,
    pub correlation_id: String,
}

impl AppError {
    /// Logs `detail` locally under a new reference code. Never pass tokens or secrets as detail.
    pub fn new(kind: ErrorKind, detail: impl std::fmt::Display) -> Self {
        let correlation_id = uuid::Uuid::new_v4().simple().to_string()[..8].to_string();
        eprintln!("[lamplighter {correlation_id}] {kind:?}: {detail}");
        Self { kind, correlation_id }
    }

    pub fn from_az(e: AzError) -> Self {
        let kind = match &e {
            AzError::Status { status: 401, .. } => ErrorKind::NotSignedIn,
            AzError::Status { status: 403, .. } => ErrorKind::Forbidden,
            AzError::Status { status: 429, .. } => ErrorKind::Throttled,
            AzError::Network(_) => ErrorKind::Network,
            _ => ErrorKind::Unexpected,
        };
        Self::new(kind, e)
    }

    /// Like `from_az`, but for log searches.
    pub fn from_logs(e: AzError) -> Self {
        match &e {
            AzError::Status { status: 403, .. } => Self::new(ErrorKind::LogsForbidden, e),
            AzError::Status { status: 400, .. } => Self::new(ErrorKind::BadSearch, e),
            _ => Self::from_az(e),
        }
    }

    /// Like `from_az`, but for changes: a 403 means "not allowed to change", not "can't read".
    pub fn from_action(e: AzError) -> Self {
        match &e {
            AzError::Status { status: 403, .. } => Self::new(ErrorKind::ActionForbidden, e),
            AzError::Status { status: 409, .. } => Self::new(ErrorKind::Busy, e),
            _ => Self::from_az(e),
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (ref {})", self.kind.message(), self.correlation_id)
    }
}

impl std::error::Error for AppError {}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut st = s.serialize_struct("AppError", 3)?;
        st.serialize_field("code", self.kind.code())?;
        st.serialize_field("message", self.kind.message())?;
        st.serialize_field("correlationId", &self.correlation_id)?;
        st.end()
    }
}
