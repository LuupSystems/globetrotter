//! The languages of a catalog, as language tags.

use serde::{Deserialize, Serialize, Serializer};
use tinystr::{TinyAsciiStr, tinystr};

/// A language, which a script and a region can narrow, such as `en`, `pt-BR` or `zh-Hant-TW`.
///
/// It is written as a [BCP 47] tag: the ISO 639-1 code of the language, then the script, then the
/// region.
/// Each has only one accepted spelling, so that the same language always has the same name in
/// configs, catalogs and the paths of generated files.
///
/// There is a constant for every language without a script and region, and all others are parsed:
///
/// ```
/// # use globetrotter_model::{Language, language::UnknownLanguage};
/// let languages = [Language::En, "pt-BR".parse()?];
/// assert_eq!(languages.map(|language| language.to_string()), ["en", "pt-BR"]);
/// # Ok::<_, UnknownLanguage>(())
/// ```
///
/// [BCP 47]: https://www.rfc-editor.org/info/bcp47
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(try_from = "String")]
pub struct Language(
    // Long enough for a script and a region, as in `zh-Hant-419`.
    TinyAsciiStr<11>,
);

/// The error for a text that is no language tag, or whose language is not known.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown language {0:?}, expected a code such as `en`, `pt-BR` or `zh-Hans`")]
pub struct UnknownLanguage(String);

impl Language {
    /// Returns the tag, such as `en` or `pt-BR`.
    #[must_use]
    pub fn code(&self) -> &str {
        self.0.as_str()
    }

    /// Returns the code of the language without its script and region, such as `pt` for `pt-BR`.
    pub(crate) fn primary_code(&self) -> &str {
        let code = self.code();
        code.split_once('-').map_or(code, |(primary, _)| primary)
    }
}

impl std::str::FromStr for Language {
    type Err = UnknownLanguage;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        let mut subtags = tag.split('-').peekable();
        let is_known = subtags.next().is_some_and(|code| CODES.contains(&code));
        subtags.next_if(|subtag| is_script(subtag));
        subtags.next_if(|subtag| is_region(subtag));
        if !is_known || subtags.next().is_some() {
            return Err(UnknownLanguage(tag.to_owned()));
        }
        tag.parse()
            .map(Self)
            .map_err(|_| UnknownLanguage(tag.to_owned()))
    }
}

/// Whether a subtag is written like an ISO 15924 script, such as `Hans`.
fn is_script(subtag: &str) -> bool {
    subtag.len() == 4
        && subtag.starts_with(|first: char| first.is_ascii_uppercase())
        && subtag.chars().skip(1).all(|c| c.is_ascii_lowercase())
}

/// Whether a subtag is written like an ISO 3166-1 country, such as `BR`, or like a UN M49 area,
/// such as `419` for Latin America.
fn is_region(subtag: &str) -> bool {
    (subtag.len() == 2 && subtag.chars().all(|c| c.is_ascii_uppercase()))
        || (subtag.len() == 3 && subtag.chars().all(|c| c.is_ascii_digit()))
}

impl TryFrom<String> for Language {
    type Error = UnknownLanguage;

    fn try_from(tag: String) -> Result<Self, Self::Error> {
        tag.parse()
    }
}

impl Serialize for Language {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.code())
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.code())
    }
}

/// Defines the known languages, each by its constant, its ISO 639-1 code and its English name.
macro_rules! languages {
    ($($constant:ident $code:literal $name:literal,)*) => {
        #[expect(
            non_upper_case_globals,
            reason = "a constant is used like the variant of an enum, as in `Language::En`"
        )]
        impl Language {
            $(
                #[doc = concat!($name, ".")]
                pub const $constant: Self = Self(tinystr!(11, $code));
            )*
        }

        /// The ISO 639-1 codes of all known languages.
        const CODES: &[&str] = &[$($code),*];
    };
}

languages! {
    Aa "aa" "Afar",
    Ab "ab" "Abkhazian",
    Af "af" "Afrikaans",
    Ak "ak" "Akan",
    Am "am" "Amharic",
    An "an" "Aragonese",
    Ar "ar" "Arabic",
    As "as" "Assamese",
    Av "av" "Avar",
    Ay "ay" "Aymara",
    Az "az" "Azerbaijani",
    Ba "ba" "Bashkir",
    Be "be" "Belarusian",
    Bg "bg" "Bulgarian",
    Bh "bh" "Bihari",
    Bi "bi" "Bislama",
    Bm "bm" "Bambara",
    Bn "bn" "Bengali",
    Bo "bo" "Tibetan",
    Br "br" "Breton",
    Bs "bs" "Bosnian",
    Ca "ca" "Catalan",
    Ce "ce" "Chechen",
    Ch "ch" "Chamorro",
    Co "co" "Corsican",
    Cr "cr" "Cree",
    Cs "cs" "Czech",
    Cu "cu" "Old Church Slavonic / Old Bulgarian",
    Cv "cv" "Chuvash",
    Cy "cy" "Welsh",
    Da "da" "Danish",
    De "de" "German",
    Dv "dv" "Divehi",
    Dz "dz" "Dzongkha",
    Ee "ee" "Ewe",
    El "el" "Greek",
    En "en" "English",
    Eo "eo" "Esperanto",
    Es "es" "Spanish",
    Et "et" "Estonian",
    Eu "eu" "Basque",
    Fa "fa" "Persian",
    Ff "ff" "Peul",
    Fi "fi" "Finnish",
    Fj "fj" "Fijian",
    Fo "fo" "Faroese",
    Fr "fr" "French",
    Fy "fy" "West Frisian",
    Ga "ga" "Irish",
    Gd "gd" "Scottish Gaelic",
    Gl "gl" "Galician",
    Gn "gn" "Guarani",
    Gu "gu" "Gujarati",
    Gv "gv" "Manx",
    Ha "ha" "Hausa",
    He "he" "Hebrew",
    Hi "hi" "Hindi",
    Ho "ho" "Hiri Motu",
    Hr "hr" "Croatian",
    Ht "ht" "Haitian",
    Hu "hu" "Hungarian",
    Hy "hy" "Armenian",
    Hz "hz" "Herero",
    Ia "ia" "Interlingua",
    Id "id" "Indonesian",
    Ie "ie" "Interlingue",
    Ig "ig" "Igbo",
    Ii "ii" "Sichuan Yi",
    Ik "ik" "Inupiak",
    Io "io" "Ido",
    Is "is" "Icelandic",
    It "it" "Italian",
    Iu "iu" "Inuktitut",
    Ja "ja" "Japanese",
    Jv "jv" "Javanese",
    Ka "ka" "Georgian",
    Kg "kg" "Kongo",
    Ki "ki" "Kikuyu",
    Kj "kj" "Kuanyama",
    Kk "kk" "Kazakh",
    Kl "kl" "Greenlandic",
    Km "km" "Cambodian",
    Kn "kn" "Kannada",
    Ko "ko" "Korean",
    Kr "kr" "Kanuri",
    Ks "ks" "Kashmiri",
    Ku "ku" "Kurdish",
    Kv "kv" "Komi",
    Kw "kw" "Cornish",
    Ky "ky" "Kirghiz",
    La "la" "Latin",
    Lb "lb" "Luxembourgish",
    Lg "lg" "Ganda",
    Li "li" "Limburgian",
    Ln "ln" "Lingala",
    Lo "lo" "Laotian",
    Lt "lt" "Lithuanian",
    Lu "lu" "Luba-Katanga",
    Lv "lv" "Latvian",
    Mg "mg" "Malagasy",
    Mh "mh" "Marshallese",
    Mi "mi" "Maori",
    Mk "mk" "Macedonian",
    Ml "ml" "Malayalam",
    Mn "mn" "Mongolian",
    Mo "mo" "Moldovan",
    Mr "mr" "Marathi",
    Ms "ms" "Malay",
    Mt "mt" "Maltese",
    My "my" "Burmese",
    Na "na" "Nauruan",
    Nb "nb" "Norwegian Bokmål",
    Nd "nd" "North Ndebele",
    Ne "ne" "Nepali",
    Ng "ng" "Ndonga",
    Nl "nl" "Dutch",
    Nn "nn" "Norwegian Nynorsk",
    No "no" "Norwegian",
    Nr "nr" "South Ndebele",
    Nv "nv" "Navajo",
    Ny "ny" "Chichewa",
    Oc "oc" "Occitan",
    Oj "oj" "Ojibwa",
    Om "om" "Oromo",
    Or "or" "Oriya",
    Os "os" "Ossetian / Ossetic",
    Pa "pa" "Panjabi / Punjabi",
    Pi "pi" "Pali",
    Pl "pl" "Polish",
    Ps "ps" "Pashto",
    Pt "pt" "Portuguese",
    Qu "qu" "Quechua",
    Rm "rm" "Raeto Romance",
    Rn "rn" "Kirundi",
    Ro "ro" "Romanian",
    Ru "ru" "Russian",
    Rw "rw" "Rwandi",
    Sa "sa" "Sanskrit",
    Sc "sc" "Sardinian",
    Sd "sd" "Sindhi",
    Se "se" "Northern Sami",
    Sg "sg" "Sango",
    Sh "sh" "Serbo-Croatian",
    Si "si" "Sinhalese",
    Sk "sk" "Slovak",
    Sl "sl" "Slovenian",
    Sm "sm" "Samoan",
    Sn "sn" "Shona",
    So "so" "Somalia",
    Sq "sq" "Albanian",
    Sr "sr" "Serbian",
    Ss "ss" "Swati",
    St "st" "Southern Sotho",
    Su "su" "Sundanese",
    Sv "sv" "Swedish",
    Sw "sw" "Swahili",
    Ta "ta" "Tamil",
    Te "te" "Telugu",
    Tg "tg" "Tajik",
    Th "th" "Thai",
    Ti "ti" "Tigrinya",
    Tk "tk" "Turkmen",
    Tl "tl" "Tagalog / Filipino",
    Tn "tn" "Tswana",
    To "to" "Tonga",
    Tr "tr" "Turkish",
    Ts "ts" "Tsonga",
    Tt "tt" "Tatar",
    Tw "tw" "Twi",
    Ty "ty" "Tahitian",
    Ug "ug" "Uyghur",
    Uk "uk" "Ukrainian",
    Ur "ur" "Urdu",
    Uz "uz" "Uzbek",
    Ve "ve" "Venda",
    Vi "vi" "Vietnamese",
    Vo "vo" "Volapük",
    Wa "wa" "Walloon",
    Wo "wo" "Wolof",
    Xh "xh" "Xhosa",
    Yi "yi" "Yiddish",
    Yo "yo" "Yoruba",
    Za "za" "Zhuang",
    Zh "zh" "Chinese",
    Zu "zu" "Zulu",
}

#[cfg(test)]
mod tests {
    use super::{CODES, Language, UnknownLanguage};
    use color_eyre::eyre;
    use similar_asserts::assert_eq as sim_assert_eq;

    /// Every spelling that is accepted is also the one that is written.
    #[test_util::test]
    fn a_tag_is_written_as_it_was_read() -> eyre::Result<()> {
        let regional = ["pt-BR", "es-419", "zh-Hans", "zh-Hant-TW", "zh-Hant-419"];
        for &code in CODES.iter().chain(&regional) {
            let language: Language = code.parse()?;
            sim_assert_eq!(have: language.to_string(), want: code);
            let json = serde_json::to_value(language)?;
            sim_assert_eq!(have: json.as_str(), want: Some(code));
            sim_assert_eq!(have: serde_json::from_value::<Language>(json)?, want: language);
        }
        sim_assert_eq!(have: "pt".parse::<Language>()?, want: Language::Pt);
        Ok(())
    }

    #[test_util::test]
    fn other_tags_are_refused() {
        for tag in [
            // No known language
            "",
            "xx",
            "enn",
            "eng",
            "EN",
            "BR",
            // Another spelling of a known one
            "pt-br",
            "pt_BR",
            "PT-BR",
            "zh-hans",
            "zh-HANS",
            " en",
            "en ",
            // Subtags in the wrong order, twice, empty or of another kind
            "zh-TW-Hant",
            "pt-BR-PT",
            "en-",
            "en--US",
            "de-1996",
            "ca-valencia",
            "en-US-x-a",
        ] {
            sim_assert_eq!(
                have: tag.parse::<Language>(),
                want: Err(UnknownLanguage(tag.to_owned()))
            );
        }
    }

    #[test_util::test]
    fn the_primary_code_leaves_out_script_and_region() -> eyre::Result<()> {
        for (tag, primary) in [("en", "en"), ("pt-BR", "pt"), ("zh-Hant-TW", "zh")] {
            sim_assert_eq!(have: tag.parse::<Language>()?.primary_code(), want: primary);
        }
        Ok(())
    }
}
