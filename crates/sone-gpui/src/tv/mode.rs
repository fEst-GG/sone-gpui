use gpui_kit::*;

const LAUNCH_FLAG: &str = "--tv";

pub struct TvMode {
    is_on: bool,
}

struct GlobalTvMode(Entity<TvMode>);

impl Global for GlobalTvMode {}

impl TvMode {
    pub fn init(is_on: bool, cx: &mut App) {
        let mode = cx.new(|_| Self { is_on });
        cx.set_global(GlobalTvMode(mode));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalTvMode>().0.clone()
    }

    pub fn is_on(&self) -> bool {
        self.is_on
    }

    pub fn set_on(&mut self, is_on: bool, cx: &mut Context<Self>) {
        if self.is_on != is_on {
            self.is_on = is_on;
            cx.notify();
        }
    }
}

pub fn requests_tv_mode<S: AsRef<str>>(
    args: impl IntoIterator<Item = S>,
    variable: Option<&str>,
) -> bool {
    variable == Some("1") || args.into_iter().any(|arg| arg.as_ref() == LAUNCH_FLAG)
}

#[cfg(test)]
mod tests {
    use super::requests_tv_mode;

    #[test]
    fn the_flag_or_the_variable_requests_tv_mode() {
        let cases: [(&[&str], Option<&str>, bool); 6] = [
            (&["--tv"], None, true),
            (&["--minimized", "--tv"], None, true),
            (&["--tvx", "tv"], None, false),
            (&[], None, false),
            (&[], Some("1"), true),
            (&[], Some("0"), false),
        ];
        for (args, variable, expected) in cases {
            assert_eq!(
                requests_tv_mode(args, variable),
                expected,
                "{args:?} {variable:?}"
            );
        }
    }
}
