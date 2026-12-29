use clap::Parser;

#[derive(Parser, Debug, Clone)]
#[command(name = "game-engine", about = "3D game engine with rollback netcode")]
pub struct CliArgs {
    #[arg(long, help = "Run in synctest mode (local-only, no network)")]
    pub synctest: bool,

    #[arg(long, default_value = "2", help = "Input delay in frames (default: 2)")]
    pub input_delay: u32,

    #[arg(long, help = "Server address to connect to (e.g. 127.0.0.1:8765)")]
    pub connect: Option<String>,

    #[arg(
        long,
        help = "Matchbox signaling URL for ggrs P2P (e.g. ws://127.0.0.1:3536)"
    )]
    pub matchbox: Option<String>,

    #[arg(long, default_value = "8765", help = "Port for the built-in server")]
    pub port: u16,

    #[arg(long, help = "Path to mod directory")]
    pub mod_dir: Option<String>,

    #[arg(
        long,
        help = "Run in fullscreen mode (default: windowed, non-resizable)"
    )]
    pub full_screen: bool,

    #[arg(
        long,
        help = "Two-player fighter mode: the farmer and the fisherman on a platform"
    )]
    pub fighter: bool,

    #[arg(
        long,
        default_value = "default",
        help = "With --fighter: the stage, a file name in assets/stages without .json"
    )]
    pub stage: String,

    #[arg(
        long,
        help = "With --fighter: draw each fighter's stage-collision diamond (ECB)"
    )]
    pub debug_ecb: bool,

    #[arg(
        long,
        help = "With --fighter: draw hurtboxes (blue) and active hitboxes (red)"
    )]
    pub debug_hitboxes: bool,

    #[arg(
        long,
        help = "Auto-exit after N seconds of successful operation (for benchmarking)"
    )]
    pub auto_exit_after_seconds: Option<u64>,
}

impl CliArgs {
    pub fn parse_or_default() -> Self {
        Self::parse()
    }

    pub fn is_synctest(&self) -> bool {
        self.synctest
    }

    pub fn input_delay_frames(&self) -> u32 {
        self.input_delay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_args() {
        let args = CliArgs::parse_from(["game-engine"]);
        assert!(!args.synctest);
        assert_eq!(args.input_delay, 2);
        assert_eq!(args.port, 8765);
        assert!(args.connect.is_none());
        assert!(args.mod_dir.is_none());
        assert!(!args.full_screen);
    }

    #[test]
    fn test_full_screen_flag() {
        let args = CliArgs::parse_from(["game-engine", "--full-screen"]);
        assert!(args.full_screen);
    }

    #[test]
    fn test_default_is_not_full_screen() {
        let args = CliArgs::parse_from(["game-engine"]);
        assert!(!args.full_screen);
    }

    #[test]
    fn test_synctest_flag() {
        let args = CliArgs::parse_from(["game-engine", "--synctest"]);
        assert!(args.synctest);
    }

    #[test]
    fn test_custom_input_delay() {
        let args = CliArgs::parse_from(["game-engine", "--input-delay", "4"]);
        assert_eq!(args.input_delay, 4);
    }

    #[test]
    fn test_connect_address() {
        let args = CliArgs::parse_from(["game-engine", "--connect", "192.168.1.1:9000"]);
        assert_eq!(args.connect.unwrap(), "192.168.1.1:9000");
    }

    #[test]
    fn test_custom_port() {
        let args = CliArgs::parse_from(["game-engine", "--port", "9999"]);
        assert_eq!(args.port, 9999);
    }

    #[test]
    fn test_matchbox_url() {
        let args = CliArgs::parse_from(["game-engine", "--matchbox", "ws://127.0.0.1:3536"]);
        assert_eq!(args.matchbox.unwrap(), "ws://127.0.0.1:3536");
    }

    #[test]
    fn test_all_flags() {
        let args = CliArgs::parse_from([
            "game-engine",
            "--synctest",
            "--input-delay",
            "3",
            "--port",
            "7777",
            "--connect",
            "10.0.0.1:7777",
            "--matchbox",
            "ws://127.0.0.1:3536",
            "--mod-dir",
            "./my-mods",
            "--full-screen",
        ]);
        assert!(args.synctest);
        assert_eq!(args.input_delay, 3);
        assert_eq!(args.port, 7777);
        assert_eq!(args.connect.unwrap(), "10.0.0.1:7777");
        assert_eq!(args.matchbox.unwrap(), "ws://127.0.0.1:3536");
        assert_eq!(args.mod_dir.unwrap(), "./my-mods");
        assert!(args.full_screen);
    }
}
