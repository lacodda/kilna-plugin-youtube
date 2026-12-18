//! What the plugin says, in the window's language: English, or Russian.

use crate::api::Failure;
use crate::text::Problem;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    En,
    Ru,
}

impl Words {
    pub fn of(language: Option<&str>) -> Self {
        match language {
            Some(code) if code.starts_with("ru") => Self::Ru,
            _ => Self::En,
        }
    }

    fn say(self, en: &str, ru: &str) -> String {
        match self {
            Self::En => en.to_owned(),
            Self::Ru => ru.to_owned(),
        }
    }

    pub fn unknown(self, command: &str) -> String {
        self.say(
            &format!("kilna-plugin-youtube does not know the command `{command}`."),
            &format!("kilna-plugin-youtube не знает команды `{command}`."),
        )
    }

    pub fn no_folders(self) -> String {
        self.say(
            "kilna handed no folders: this kilna is older than 0.224, and cannot sign a space in.",
            "kilna не передала папок: эта kilna старше 0.224 и не умеет входить в пространство.",
        )
    }

    pub fn no_client(self) -> String {
        self.say(
            "Set the OAuth client file in Settings - Plugins first: the client_secret.json of your Google Cloud project. Once is enough for every space of this machine.",
            "Сначала укажите файл OAuth-клиента в «Настройки - Плагины»: client_secret.json вашего проекта Google Cloud. Одного раза хватит всем пространствам этой машины.",
        )
    }

    pub fn bad_client(self, path: &str, why: &str) -> String {
        self.say(
            &format!("The OAuth client file {path} cannot be read: {why}."),
            &format!("Файл OAuth-клиента {path} не читается: {why}."),
        )
    }

    pub fn signed_out(self) -> String {
        self.say(
            "This space is not signed in to YouTube, or its sign-in was withdrawn. Sign in under Settings - Plugins.",
            "Это пространство не вошло в YouTube, или вход отозван. Войдите в «Настройки - Плагины».",
        )
    }

    pub fn sign_in_lapsed(self) -> String {
        self.say(
            "The sign-in this space had was withdrawn or has run out: sign in again.",
            "Вход этого пространства отозван или истёк: войдите снова.",
        )
    }

    pub fn opening_browser(self) -> String {
        self.say(
            "Choose the channel's account in the browser…",
            "Выберите аккаунт канала в браузере…",
        )
    }

    pub fn sign_in_refused(self, why: &str) -> String {
        self.say(
            &format!("The sign-in was not given: {why}."),
            &format!("Вход не разрешён: {why}."),
        )
    }

    pub fn sign_in_timed_out(self) -> String {
        self.say(
            "Nobody signed in within nine minutes.",
            "За девять минут никто не вошёл.",
        )
    }

    pub fn no_channel(self) -> String {
        self.say(
            "The account signed in owns no YouTube channel. Choose the channel's own account, or its brand account.",
            "У вошедшего аккаунта нет канала YouTube. Выберите аккаунт самого канала или его бренд-аккаунт.",
        )
    }

    pub fn another_channel(self, kept: &str, now: &str) -> String {
        self.say(
            &format!("This space signed in as {kept}, but YouTube now answers as {now}. Sign in again."),
            &format!("Это пространство входило как {kept}, а YouTube теперь отвечает как {now}. Войдите заново."),
        )
    }

    pub fn page_signed_in(self) -> String {
        self.say(
            "Signed in. You can close this tab and go back to kilna.",
            "Вход выполнен. Вкладку можно закрыть и вернуться в kilna.",
        )
    }

    pub fn problem(self, problem: &Problem) -> String {
        match problem {
            Problem::NoTitle => self.say("the title is empty", "заголовок пуст"),
            Problem::TitleTooLong(length) => self.say(
                &format!("the title is {length} characters, YouTube takes 100"),
                &format!("в заголовке {length} символов, YouTube принимает 100"),
            ),
            Problem::AngleBrackets => self.say(
                "the words hold < or >, which YouTube refuses",
                "в текстах есть < или >, YouTube их не принимает",
            ),
            Problem::DescriptionTooLong(length) => self.say(
                &format!("the description is {length} characters, YouTube takes 5000"),
                &format!("в описании {length} символов, YouTube принимает 5000"),
            ),
        }
    }

    pub fn not_sent(self, problems: &str) -> String {
        self.say(
            &format!("Nothing was sent: {problems}."),
            &format!("Ничего не отправлено: {problems}."),
        )
    }

    pub fn no_file(self, path: &str) -> String {
        self.say(
            &format!("The video {path} is not there."),
            &format!("Видео {path} нет на месте."),
        )
    }

    pub fn no_video(self) -> String {
        self.say(
            "kilna handed no video for this release.",
            "kilna не передала видео для этого выпуска.",
        )
    }

    pub fn bad_subject(self) -> String {
        self.say(
            "kilna handed no release to put out.",
            "kilna не передала выпуска для выкладки.",
        )
    }

    pub fn nothing_left(self, link: &str) -> String {
        self.say(
            &format!("Already on the channel: {link}. Nothing was left to do."),
            &format!("Уже на канале: {link}. Делать больше нечего."),
        )
    }

    pub fn processing_failed(self) -> String {
        self.say(
            "YouTube could not process the video: look at it in YouTube Studio.",
            "YouTube не смог обработать видео: посмотрите его в YouTube Studio.",
        )
    }

    pub fn twins(self, count: usize, title: &str) -> String {
        self.say(
            &format!("{count} videos on the channel are titled “{title}”: link the right one in kilna by hand."),
            &format!("На канале {count} видео с названием «{title}»: впишите ссылку на нужное в kilna руками."),
        )
    }

    /// When the quota day turns, on this machine's clock.
    pub fn turns_here(self, at: &str) -> String {
        self.say(
            &format!("That is {at} on this computer's clock."),
            &format!("По часам этого компьютера это {at}."),
        )
    }

    pub fn reading_channel(self) -> String {
        self.say("Reading the channel", "Читаю канал")
    }

    /// What `links` read, in a line.
    pub fn links_read(self, videos: usize, linked: usize) -> String {
        self.say(
            &format!(
                "The channel holds {videos} videos; {linked} of them were linked in kilna already."
            ),
            &format!("На канале видео: {videos}; из них уже связаны в kilna: {linked}."),
        )
    }

    /// A release whose title the channel holds more than once, none of them
    /// alone on its day.
    pub fn link_twins(self, count: usize) -> String {
        self.say(
            &format!("{count} videos of this title, and the day tells none apart: link it by hand"),
            &format!(
                "видео с таким названием: {count}, и день не выделяет ни одно - свяжите руками"
            ),
        )
    }

    /// A video another release of the same title took.
    pub fn link_taken(self) -> String {
        self.say(
            "its one video of this title went to another release of the same title: link it by hand",
            "единственное видео с таким названием досталось другому выпуску с тем же названием - свяжите руками",
        )
    }

    /// A private video with no moment: its link would say nothing of going
    /// out.
    pub fn link_draft(self) -> String {
        self.say(
            "private, with no time to go public: link it once it is booked",
            "приватное, без времени публикации - свяжите, когда оно будет запланировано",
        )
    }

    /// A video no release of the space is titled as.
    pub fn link_stray(self) -> String {
        self.say(
            "no release of this space has this title",
            "в этом пространстве нет выпуска с таким названием",
        )
    }

    /// A release found out on another day than it was planned for.
    pub fn link_other_day(self, day: &str) -> String {
        self.say(
            &format!("on YouTube on {day}"),
            &format!("на YouTube {day}"),
        )
    }

    pub fn checking(self) -> String {
        self.say("Checking the channel", "Проверяю канал")
    }

    pub fn looking(self) -> String {
        self.say("Looking for it on the channel", "Ищу его на канале")
    }

    pub fn sending(self) -> String {
        self.say("Sending the video", "Отправляю видео")
    }

    pub fn waiting_processing(self) -> String {
        self.say(
            "Waiting for YouTube to process the short, for its cover",
            "Жду, пока YouTube обработает шортс, чтобы поставить обложку",
        )
    }

    pub fn already_there(self, link: &str) -> String {
        self.say(
            &format!("Already on the channel: {link}. Linked, not sent again."),
            &format!("Уже на канале: {link}. Ссылка сохранена, повторно не отправлено."),
        )
    }

    pub fn sent(self, link: &str) -> String {
        self.say(&format!("Sent: {link}."), &format!("Отправлено: {link}."))
    }

    pub fn cover_set(self) -> String {
        self.say("The cover is set.", "Обложка поставлена.")
    }

    pub fn cover_waits(self) -> String {
        self.say(
            "The cover waits: YouTube has not processed the short yet. Put it out again later, and only the cover goes.",
            "Обложка ждёт: YouTube ещё не обработал шортс. Выложите выпуск ещё раз позже - уйдёт только обложка.",
        )
    }

    pub fn cover_not_set(self, why: &str) -> String {
        self.say(
            &format!("The cover was not set ({why}): set it in YouTube Studio, or put the release out again tomorrow."),
            &format!("Обложка не поставлена ({why}): поставьте её в YouTube Studio или выложите выпуск ещё раз завтра."),
        )
    }

    pub fn added_to(self, names: &str) -> String {
        self.say(
            &format!("Added to: {names}."),
            &format!("Добавлено в плейлисты: {names}."),
        )
    }

    pub fn no_playlist(self, names: &str) -> String {
        self.say(
            &format!("No such playlists on the channel, left out: {names}. “Make missing playlists” in Settings - Plugins makes them."),
            &format!("На канале нет плейлистов, пропущены: {names}. «Создавать недостающие плейлисты» в «Настройки - Плагины» создаёт их."),
        )
    }

    pub fn declared(self) -> String {
        self.say(
            "Declared as made with AI, with no paid promotion.",
            "Отмечено как созданное с ИИ, без платного продвижения.",
        )
    }

    pub fn after_upload(self, what: &str, why: &str) -> String {
        self.say(
            &format!("The video is on the channel, but {what} did not go: {why}"),
            &format!("Видео на канале, но {what} не удалось: {why}"),
        )
    }

    pub fn the_cover(self) -> &'static str {
        match self {
            Self::En => "the cover",
            Self::Ru => "обложку поставить",
        }
    }

    pub fn the_playlists(self) -> &'static str {
        match self {
            Self::En => "the playlists",
            Self::Ru => "добавить в плейлисты",
        }
    }

    pub fn failure(self, failure: &Failure) -> String {
        match failure {
            Failure::DayCannotPay { needs, left } => self.say(
                &format!("The project's quota for today has {left} units left, and this needs {needs}. It turns at midnight Pacific time."),
                &format!("В квоте проекта на сегодня осталось {left} единиц, а нужно {needs}. Сутки сменятся в полночь по тихоокеанскому времени."),
            ),
            Failure::Quota => self.say(
                "YouTube says the project's quota for today is spent. It turns at midnight Pacific time.",
                "YouTube отвечает, что квота проекта на сегодня исчерпана. Сутки сменятся в полночь по тихоокеанскому времени.",
            ),
            Failure::SignedOut => self.signed_out(),
            Failure::Refused { status, reason, message } => self.say(
                &format!("YouTube refused ({status} {reason}): {message}"),
                &format!("YouTube отказал ({status} {reason}): {message}"),
            ),
            Failure::Network(why) => self.say(
                &format!("YouTube could not be reached: {why}"),
                &format!("YouTube недоступен: {why}"),
            ),
            Failure::Local(why) => why.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_in_russian_is_answered_in_russian_and_any_other_in_english() {
        assert_eq!(Words::of(Some("ru")), Words::Ru);
        assert_eq!(Words::of(Some("en")), Words::En);
        assert_eq!(Words::of(Some("es")), Words::En);
        assert_eq!(Words::of(None), Words::En);
        assert!(Words::Ru.checking().starts_with("Проверяю"));
    }
}
