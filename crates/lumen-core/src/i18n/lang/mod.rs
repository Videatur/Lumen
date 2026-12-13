//! One module per language, named by its ISO 639-1 code.

mod bg;
mod cs;
mod da;
mod de;
mod el;
mod en;
mod es;
mod et;
mod fi;
mod fr;
mod ga;
mod hr;
mod hu;
mod it;
mod lt;
mod lv;
mod mt;
mod nl;
mod pl;
mod pt;
mod ro;
mod sk;
mod sl;
mod sv;

use super::{Lang, Messages};

/// No-break space and narrow no-break space, the CLDR group separators.
pub(super) const NBSP: char = '\u{a0}';
pub(super) const NNBSP: char = '\u{202f}';

pub(super) const fn messages(lang: Lang) -> &'static Messages {
    match lang {
        Lang::Bg => &bg::MESSAGES,
        Lang::Cs => &cs::MESSAGES,
        Lang::Da => &da::MESSAGES,
        Lang::De => &de::MESSAGES,
        Lang::El => &el::MESSAGES,
        Lang::En => &en::MESSAGES,
        Lang::Es => &es::MESSAGES,
        Lang::Et => &et::MESSAGES,
        Lang::Fi => &fi::MESSAGES,
        Lang::Fr => &fr::MESSAGES,
        Lang::Ga => &ga::MESSAGES,
        Lang::Hr => &hr::MESSAGES,
        Lang::Hu => &hu::MESSAGES,
        Lang::It => &it::MESSAGES,
        Lang::Lt => &lt::MESSAGES,
        Lang::Lv => &lv::MESSAGES,
        Lang::Mt => &mt::MESSAGES,
        Lang::Nl => &nl::MESSAGES,
        Lang::Pl => &pl::MESSAGES,
        Lang::Pt => &pt::MESSAGES,
        Lang::Ro => &ro::MESSAGES,
        Lang::Sk => &sk::MESSAGES,
        Lang::Sl => &sl::MESSAGES,
        Lang::Sv => &sv::MESSAGES,
    }
}
