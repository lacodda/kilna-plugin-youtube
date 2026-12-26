//! What the plugin says, in the window's language: English, or Russian.

use crate::api::Failure;
use crate::quota::Count;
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

    pub fn reading_numbers(self) -> String {
        self.say("Reading the videos' numbers", "Читаю цифры видео")
    }

    pub fn reading_watched(self) -> String {
        self.say("Reading watch time", "Читаю время просмотра")
    }

    pub fn reading_pages(self, done: usize, of: usize) -> String {
        self.say(
            &format!("Reading the videos' pages: {done} of {of}"),
            &format!("Читаю страницы видео: {done} из {of}"),
        )
    }

    /// What `numbers` read, in a line.
    pub fn numbers_read(self, read: usize, asked: usize) -> String {
        self.say(
            &format!("Read the numbers of {read} of {asked} releases."),
            &format!("Прочитаны цифры: {read} из {asked}."),
        )
    }

    pub fn not_a_video(self) -> String {
        self.say(
            "its link is not a YouTube video",
            "его ссылка - не видео YouTube",
        )
    }

    pub fn not_on_youtube(self) -> String {
        self.say(
            "not on YouTube: removed, or hidden from this account",
            "нет на YouTube: удалено или скрыто от этого аккаунта",
        )
    }

    /// Why a video that is not there has no numbers.
    pub fn deleted_there(self) -> String {
        self.say("deleted on YouTube", "удалено на YouTube")
    }

    pub fn reading_standings(self) -> String {
        self.say("Asking who can see the videos", "Узнаю, кому видны видео")
    }

    pub fn setting_standing(self) -> String {
        self.say("Changing who can see it", "Меняю, кому оно видно")
    }

    /// What `availability` read, in a line.
    pub fn standings_read(self, read: usize, asked: usize) -> String {
        self.say(
            &format!("YouTube said who can see {read} of {asked} releases."),
            &format!("YouTube сказал, кому виден выпуск: {read} из {asked}."),
        )
    }

    pub fn reading_playlist(self, name: &str) -> String {
        self.say(&format!("Reading “{name}”"), &format!("Читаю «{name}»"))
    }

    pub fn setting_playlist(self, name: &str) -> String {
        self.say(
            &format!("Bringing “{name}” up to date"),
            &format!("Привожу «{name}» в порядок"),
        )
    }

    /// What `playlists` read, in a line.
    pub fn playlists_read(self, playlists: usize, videos: usize) -> String {
        self.say(
            &format!("Playlists read on the channel: {playlists}, with {videos} videos in them."),
            &format!("Прочитано плейлистов на канале: {playlists}, роликов в них: {videos}."),
        )
    }

    /// What `set_playlists` did, in a line.
    pub fn playlists_set(self, playlists: usize, changes: usize) -> String {
        self.say(
            &format!("Playlists brought up to date: {playlists}, changes made: {changes}."),
            &format!("Плейлистов приведено в порядок: {playlists}, правок сделано: {changes}."),
        )
    }

    /// The page kilna keeps leads to no playlist of the channel.
    pub fn playlist_gone(self) -> String {
        self.say(
            "the channel has no such playlist any more: clear its page in kilna to make it anew",
            "на канале больше нет такого плейлиста: сотрите его адрес в kilna, чтобы создать заново",
        )
    }

    /// YouTube keeps the playlist in an order of its own.
    pub fn playlist_sorts_itself(self) -> String {
        self.say(
            "YouTube sorts this playlist by itself, so nothing in it was moved: choose Manual for its order in YouTube Studio",
            "YouTube сортирует этот плейлист сам, поэтому порядок не изменён: выберите для него ручной порядок в YouTube Studio",
        )
    }

    pub fn not_put_in(self, playlist: &str, why: &str) -> String {
        self.say(
            &format!("not put in “{playlist}”: {why}"),
            &format!("не добавлен в «{playlist}»: {why}"),
        )
    }

    /// A private video booked to go public, by this machine's clock.
    pub fn goes_public(self, at: jiff::Timestamp) -> String {
        let at = at.to_zoned(jiff::tz::TimeZone::system());
        self.say(
            &format!("goes public there on {}", at.strftime("%-d %b %Y, %H:%M")),
            &format!("откроется там {}", at.strftime("%d.%m.%Y в %H:%M")),
        )
    }

    /// YouTube turned the video down, in its own word for why.
    pub fn rejected(self, why: &str) -> String {
        let why = if why.is_empty() {
            String::new()
        } else {
            format!(": {why}")
        };
        self.say(
            &format!("turned down by YouTube{why}"),
            &format!("отклонено YouTube{why}"),
        )
    }

    /// Nothing is deleted from here, whoever asks.
    pub fn never_deletes(self) -> String {
        self.say(
            "The plugin opens a video, leaves it by link or closes it, and never deletes one: that is done in YouTube Studio.",
            "Плагин открывает видео, оставляет по ссылке или закрывает, но не удаляет: удаляют в YouTube Studio.",
        )
    }

    pub fn no_numbers(self) -> String {
        self.say(
            "YouTube said none of its numbers",
            "YouTube не назвал ни одной его цифры",
        )
    }

    /// The API refused, and the pages were read instead.
    pub fn read_from_pages(self, why: &str) -> String {
        self.say(
            &format!("{why} Views, likes and comments were read from each video's page instead; watch time and subscribers need the API."),
            &format!("{why} Просмотры, лайки и комментарии прочитаны со страницы каждого видео; время просмотра и подписки - только через API."),
        )
    }

    pub fn reading_comments(self, read: usize) -> String {
        self.say(
            &format!("Reading the comments: {read} so far"),
            &format!("Читаю комментарии: прочитано {read}"),
        )
    }

    pub fn reading_waiting(self, of: usize) -> String {
        self.say(
            &format!("Looking again at {of} comments that wait for an answer"),
            &format!("Смотрю ещё раз {of} комментариев, ждущих ответа"),
        )
    }

    pub fn reading_comment_pages(self, done: usize, of: usize) -> String {
        self.say(
            &format!("Reading the comments on the videos' pages: {done} of {of}"),
            &format!("Читаю комментарии на страницах видео: {done} из {of}"),
        )
    }

    /// What `comments` read, in a line.
    pub fn comments_read(self, threads: usize, answered: usize) -> String {
        self.say(
            &format!("Read {threads} comments, {answered} of them answered by the channel."),
            &format!("Прочитано комментариев: {threads}, из них канал ответил на {answered}."),
        )
    }

    /// The comments were read from the pages: the API refused.
    pub fn comments_from_pages(self, why: &str) -> String {
        self.say(
            &format!("{why} The comments were read from the pages of the space's videos instead, with their days as near as a page says them."),
            &format!("{why} Комментарии прочитаны со страниц видео пространства, а их дни - настолько точно, насколько их называет страница."),
        )
    }

    pub fn posting(self) -> String {
        self.say("Posting the answer", "Публикую ответ")
    }

    pub fn answer_posted(self) -> String {
        self.say(
            "The answer is up under the comment.",
            "Ответ опубликован под комментарием.",
        )
    }

    pub fn no_thread(self) -> String {
        self.say(
            "kilna named no comment to answer.",
            "kilna не назвала комментарий, на который отвечать.",
        )
    }

    pub fn no_answer(self) -> String {
        self.say(
            "The answer is empty: write it first.",
            "Ответ пуст: сначала напишите его.",
        )
    }

    /// The analytics could not be read; the public counts were.
    pub fn watched_failed(self, failure: &Failure) -> String {
        let off = matches!(
            failure,
            Failure::Refused { reason, message, .. }
                if reason == "accessNotConfigured"
                    || reason == "SERVICE_DISABLED"
                    || message.contains("has not been used")
                    || message.contains("is disabled")
        );
        if off {
            return self.say(
                "Watch time and subscribers need the YouTube Analytics API turned on in your Google Cloud project (APIs & Services - Library); views, likes and comments were read.",
                "Для времени просмотра и подписок включите YouTube Analytics API в проекте Google Cloud (APIs & Services - Library); просмотры, лайки и комментарии прочитаны.",
            );
        }
        let why = self.failure(failure);
        self.say(
            &format!("Watch time and subscribers were not read: {why}"),
            &format!("Время просмотра и подписки не прочитаны: {why}"),
        )
    }

    pub fn checking(self) -> String {
        self.say("Checking the channel", "Проверяю канал")
    }

    /// `pins` found nothing to look at: no release out has a pinned
    /// comment, or every one is up as written.
    pub fn pins_up(self, up: usize) -> String {
        if up == 0 {
            self.say(
                "No release out on YouTube has a pinned comment written in kilna.",
                "Ни у одного вышедшего на YouTube выпуска нет закрепа, написанного в kilna.",
            )
        } else {
            self.say(
                &format!("Every pinned comment is up as written: {up}."),
                &format!("Все закрепы уже стоят так, как написаны: {up}."),
            )
        }
    }

    pub fn looking_under(self, done: usize, of: usize) -> String {
        self.say(
            &format!("Looking under the videos: {done} of {of}"),
            &format!("Смотрю под видео: {done} из {of}"),
        )
    }

    /// What `pins` found to do, and what doing it costs.
    pub fn pins_looked(
        self,
        post: usize,
        change: usize,
        found: usize,
        units: u32,
        left: u32,
    ) -> String {
        let mut said = self.say(
            &format!("To post: {post}. To change in place: {change}."),
            &format!("Опубликовать: {post}. Поправить на месте: {change}."),
        );
        if found > 0 {
            said.push(' ');
            said.push_str(&self.say(
                &format!("Up already, as written: {found}."),
                &format!("Уже стоят так, как написаны: {found}."),
            ));
        }
        if units > 0 {
            said.push(' ');
            said.push_str(&self.say(
                &format!("Each costs 50 units: {units} in all, of the {left} today has left."),
                &format!("Каждый стоит 50 единиц: всего {units} из {left}, оставшихся на сегодня."),
            ));
        }
        said
    }

    pub fn pin_no_video(self) -> String {
        self.say(
            "YouTube has no video under its link.",
            "У YouTube нет видео по его ссылке.",
        )
    }

    pub fn pin_other_channel(self) -> String {
        self.say(
            "The video is on another channel than the one this space is signed in to.",
            "Видео на другом канале, не на том, в который вошло это пространство.",
        )
    }

    pub fn pin_not_public(self) -> String {
        self.say(
            "Not public yet: YouTube takes no comment under it until it is.",
            "Ещё не публичное: YouTube не принимает под ним комментарии, пока оно не выйдет.",
        )
    }

    pub fn pin_crowded(self, comments: usize) -> String {
        self.say(
            &format!("The channel has {comments} comments under it, and YouTube does not say which is pinned: change that one in Studio."),
            &format!("Под ним {comments} комментариев канала, а какой из них закреплён, YouTube не говорит: поправьте его в Studio."),
        )
    }

    pub fn posting_pins(self, done: usize, of: usize) -> String {
        self.say(
            &format!("Putting up pinned comments: {done} of {of}"),
            &format!("Ставлю закрепы: {done} из {of}"),
        )
    }

    /// What `pins` put up.
    pub fn pins_done(self, posted: usize, changed: usize) -> String {
        let mut said = self.say(
            &format!("Posted: {posted}. Changed in place: {changed}."),
            &format!("Опубликовано: {posted}. Поправлено на месте: {changed}."),
        );
        if posted > 0 {
            said.push(' ');
            said.push_str(&self.say(
                "YouTube does not let a program pin a comment: open each new one, and choose Pin in its menu.",
                "YouTube не даёт программе закрепить комментарий: откройте каждый новый и выберите «Закрепить» в его меню.",
            ));
        }
        said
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
            Failure::NoUploadsLeft => self.say(
                "The project's uploads for today are all spent; its units are counted apart. The day turns at midnight Pacific time.",
                "Загрузки проекта на сегодня кончились; единицы квоты считаются отдельно. Сутки сменятся в полночь по тихоокеанскому времени.",
            ),
            Failure::Quota(Count::Uploads) => self.say(
                "YouTube says the project's uploads for today are spent. The day turns at midnight Pacific time.",
                "YouTube отвечает, что загрузки проекта на сегодня исчерпаны. Сутки сменятся в полночь по тихоокеанскому времени.",
            ),
            Failure::Quota(Count::Units) => self.say(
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
