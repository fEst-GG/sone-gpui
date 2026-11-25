const SMALL_BELOW_WIDTH: f32 = 1600.;
const LARGE_ABOVE_WIDTH: f32 = 2560.;
const LYRICS_HEIGHT_VMIN: f32 = 80.;
const LYRICS_MAX_HEIGHT: f32 = 1000.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TierConfig {
    pub line_height: f32,
    pub line_size: f32,
    pub padding: f32,
    pub gap: f32,
    pub cover_vmin: f32,
    pub solo_cover_vmin: f32,
    pub cover_max: f32,
    pub title_size: f32,
    pub artist_size: f32,
    pub icon_size: f32,
}

impl Tier {
    pub fn for_width(width: f32) -> Self {
        if width > LARGE_ABOVE_WIDTH {
            Self::Large
        } else if width < SMALL_BELOW_WIDTH {
            Self::Small
        } else {
            Self::Medium
        }
    }

    pub fn config(self) -> TierConfig {
        match self {
            Self::Small => TierConfig {
                line_height: 48.,
                line_size: 36.,
                padding: 96.,
                gap: 64.,
                cover_vmin: 55.,
                solo_cover_vmin: 65.,
                cover_max: 500.,
                title_size: 20.,
                artist_size: 14.,
                icon_size: 20.,
            },
            Self::Medium => TierConfig {
                line_height: 80.,
                line_size: 60.,
                padding: 208.,
                gap: 160.,
                cover_vmin: 70.,
                solo_cover_vmin: 80.,
                cover_max: 800.,
                title_size: 28.,
                artist_size: 18.,
                icon_size: 26.,
            },
            Self::Large => TierConfig {
                line_height: 112.,
                line_size: 96.,
                padding: 288.,
                gap: 224.,
                cover_vmin: 75.,
                solo_cover_vmin: 85.,
                cover_max: 1200.,
                title_size: 38.,
                artist_size: 24.,
                icon_size: 34.,
            },
        }
    }
}

impl TierConfig {
    pub fn lyrics_size(&self, viewport_width: f32, viewport_height: f32) -> (f32, f32) {
        let cover = self.cover_size(true, viewport_width, viewport_height);
        let width = viewport_width - 2. * self.padding - cover - self.gap;
        let height = (LYRICS_HEIGHT_VMIN * viewport_width.min(viewport_height) / 100.)
            .min(LYRICS_MAX_HEIGHT);
        (width.max(0.), height)
    }

    pub fn cover_size(
        &self,
        is_lyrics_shown: bool,
        viewport_width: f32,
        viewport_height: f32,
    ) -> f32 {
        let vmin = viewport_width.min(viewport_height) / 100.;
        let percent = if is_lyrics_shown {
            self.cover_vmin
        } else {
            self.solo_cover_vmin
        };
        (percent * vmin).min(self.cover_max)
    }
}

#[cfg(test)]
mod tests {
    use super::Tier;

    #[test]
    fn the_tier_follows_the_window_width_at_1600_and_2560() {
        assert_eq!(Tier::for_width(1599.), Tier::Small);
        assert_eq!(Tier::for_width(1600.), Tier::Medium);
        assert_eq!(Tier::for_width(2560.), Tier::Medium);
        assert_eq!(Tier::for_width(2561.), Tier::Large);
    }

    #[test]
    fn the_cover_is_a_share_of_the_shorter_side_up_to_the_tier_maximum() {
        let medium = Tier::Medium.config();
        assert_eq!(medium.cover_size(false, 1270., 800.), 640.);
        assert_eq!(medium.cover_size(true, 1270., 800.), 560.);
        assert_eq!(medium.cover_size(false, 1270., 1400.), 800.);
        assert_eq!(Tier::Small.config().cover_size(true, 800., 600.), 330.);
    }

    #[test]
    fn the_lyrics_get_what_the_cover_padding_and_gap_leave_and_four_fifths_of_the_shorter_side() {
        let medium = Tier::Medium.config();
        assert_eq!(
            medium.lyrics_size(1600., 900.),
            (1600. - 416. - 630. - 160., 720.)
        );
        assert_eq!(medium.lyrics_size(500., 900.).0, 0.);
        assert_eq!(medium.lyrics_size(2000., 2000.).1, 1000.);
    }
}
