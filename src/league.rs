#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeagueProcess {
    Client,
    Match,
    Other,
}

impl LeagueProcess {
    pub fn from_name(name: &str) -> Self {
        if name.eq_ignore_ascii_case("League of Legends.exe") {
            Self::Match
        } else if [
            "LeagueClient.exe",
            "LeagueClientUx.exe",
            "LeagueClientUxRender.exe",
        ]
        .iter()
        .any(|client| name.eq_ignore_ascii_case(client))
        {
            Self::Client
        } else {
            Self::Other
        }
    }
}

#[derive(Default)]
pub struct LeagueFollow {
    active: bool,
    last_foreground: Option<u32>,
}

impl LeagueFollow {
    pub fn select(&mut self, pid: u32, process: LeagueProcess) {
        self.active = process != LeagueProcess::Other;
        self.last_foreground = Some(pid);
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn check(&mut self, foreground: Option<u32>, capture: Option<u32>) -> Option<u32> {
        if !self.active || self.last_foreground == foreground {
            return None;
        }
        self.last_foreground = foreground;
        foreground.filter(|pid| Some(*pid) != capture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_league_client_game_and_other_riot_processes() {
        assert_eq!(
            LeagueProcess::from_name("LeagueClientUx.exe"),
            LeagueProcess::Client
        );
        assert_eq!(
            LeagueProcess::from_name("LEAGUE OF LEGENDS.EXE"),
            LeagueProcess::Match
        );
        assert_eq!(
            LeagueProcess::from_name("RiotClientServices.exe"),
            LeagueProcess::Other
        );
        assert_eq!(
            LeagueProcess::from_name("VALORANT-Win64-Shipping.exe"),
            LeagueProcess::Other
        );
    }

    #[test]
    fn follows_new_matches_without_restarting_on_a_focus_change() {
        let mut follow = LeagueFollow::default();
        follow.select(100, LeagueProcess::Client);
        assert!(follow.active());
        assert_eq!(follow.check(Some(100), None), None);
        assert_eq!(follow.check(Some(200), None), Some(200));
        assert_eq!(follow.check(Some(200), Some(200)), None);
        assert_eq!(follow.check(None, Some(200)), None);
        assert_eq!(follow.check(Some(200), Some(200)), None);
        assert_eq!(follow.check(Some(300), Some(200)), Some(300));
        follow.select(400, LeagueProcess::Other);
        assert!(!follow.active());
        assert_eq!(follow.check(Some(500), Some(400)), None);
    }
}
