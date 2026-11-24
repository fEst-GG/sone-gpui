use gpui_kit::FontWeight;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeRole {
    DisplayLarge,
    DisplayMedium,
    DisplaySmall,
    HeadlineLarge,
    HeadlineMedium,
    HeadlineSmall,
    TitleLarge,
    TitleMedium,
    TitleSmall,
    BodyLarge,
    BodyMedium,
    BodySmall,
    LabelLarge,
    LabelMedium,
    LabelSmall,
}

const WEIGHT_REGULAR: FontWeight = FontWeight(400.);
const WEIGHT_MEDIUM: FontWeight = FontWeight(500.);
const WEIGHT_BOLD: FontWeight = FontWeight(700.);

const TYPESCALE: [(TypeRole, FontWeight, FontWeight); 15] = [
    (TypeRole::DisplayLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::DisplayMedium, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::DisplaySmall, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::HeadlineLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::HeadlineMedium, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::HeadlineSmall, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::TitleLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::TitleMedium, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::TitleSmall, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::BodyLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::BodyMedium, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::BodySmall, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::LabelLarge, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::LabelMedium, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::LabelSmall, WEIGHT_MEDIUM, WEIGHT_BOLD),
];

impl TypeRole {
    pub fn weight(self) -> FontWeight {
        TYPESCALE[self as usize].1
    }

    pub fn emphasized_weight(self) -> FontWeight {
        TYPESCALE[self as usize].2
    }
}

#[cfg(test)]
mod tests {
    use super::{TypeRole, TYPESCALE};

    #[test]
    fn typescale_rows_follow_the_role_order() {
        for (index, (role, _, _)) in TYPESCALE.iter().enumerate() {
            assert_eq!(*role as usize, index);
        }
    }

    #[test]
    fn typescale_weights_match_material_3_expressive() {
        let read_weights = |role: TypeRole| (role.weight().0, role.emphasized_weight().0);
        assert_eq!(read_weights(TypeRole::DisplayLarge), (400., 500.));
        assert_eq!(read_weights(TypeRole::HeadlineSmall), (400., 500.));
        assert_eq!(read_weights(TypeRole::TitleLarge), (400., 500.));
        assert_eq!(read_weights(TypeRole::TitleMedium), (500., 700.));
        assert_eq!(read_weights(TypeRole::TitleSmall), (500., 700.));
        assert_eq!(read_weights(TypeRole::BodySmall), (400., 500.));
        assert_eq!(read_weights(TypeRole::LabelLarge), (500., 700.));
        assert_eq!(read_weights(TypeRole::LabelSmall), (500., 700.));
    }
}
