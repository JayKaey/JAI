//! The kit: the features Sir chose on 2026-11-13, behind one door. Each is asked for in his
//! own words on the fast path (`command`), carried out by name (`run_tool`) and answers for
//! itself in one short line (`features::spoken`); none of them is in the language model's
//! tool list, whose room is spoken for (`brain::the_whole_prompt_fits_the_context_window`).
//!
//! What they keep (notes, snippets, rules, desk layouts) lives in one small table of the
//! memory database (`kit_store`), read and written through `put` / `get` / `list` / `remove`.
//! A scripted session and the tests keep it in memory only: nothing of Sir's is read or
//! touched there. What they show as plain text (the notebook, a report) is a block of the
//! board like any other (`show_text`), drawn each frame by `show`.

use crate::tools::ToolContext;
use serde_json::Value;
use std::sync::Mutex;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The tools of the kit, by name.
pub const TOOLS: &[&str] = &[
    "take_dictation",
    "type_snippet",
    "press_keys",
    "notebook",
    "sleep_timer",
    "whenever_rule",
    "monitor_brightness",
    "desk_layout",
    "portrait_dashboard",
    "read_aloud",
    "pronunciation_coach",
    "say_like",
    "hearing_log",
    "known_guest",
    "evening_recap",
    "internet_doctor",
    "privacy_board",
    "show_changes",
    "memory_backup",
    "subtitle_place",
    "block_places",
    "notification_history",
    "scheduled_order",
    "games",
    "next_lesson",
    "grades",
    "school_day",
    "pc_helper",
    "code_helper",
    crate::pc_settings::TOOL,
    crate::workshop::TOOL,
    "spell_word",
    crate::word_lookup::TOOL,
    crate::prices::TOOL,
    "put_away",
    "equation",
    "what_to_wear",
    "birthdays",
    "accounts",
    "other_pc",
    "admin",
    crate::news::TOOL,
    "where_was_i",
    "countdowns",
    "file_helper",
    "desk_helper",
    "pc_warnings",
    crate::os_orders::TOOL,
    crate::dualboot::TOOL,
    crate::focus_sounds::TOOL,
    crate::party_lyrics::TOOL,
    crate::situations::TOOL,
    crate::youtube::TOOL,
    crate::tones::TOOL,
    crate::drill::TOOL,
    crate::sing::TOOL,
    crate::animal_game::TOOL,
    crate::video_words::TOOL,
    crate::interpreter::TOOL,
    crate::this_day::TOOL,
    crate::cooking::TOOL,
    crate::northern_lights::TOOL,
    crate::ride_planner::TOOL,
    crate::air::TOOL,
    crate::place_game::TOOL,
    crate::shown_picture::TOOL,
    crate::song_quiz::TOOL,
    crate::states::TOOL,
    crate::missing::TOOL,
    crate::light_talk::TOOL,
    crate::batteries::TOOL,
    crate::eject::TOOL,
    crate::headset::TOOL,
    crate::qr_read::TOOL,
    crate::processor_share::TOOL,
    crate::larger_mind::TOOL,
    crate::screen_recorder::TOOL,
    crate::music_memory::TOOL,
    crate::printer_link::TOOL,
    crate::target_practice::TOOL,
    crate::light_pen::TOOL,
    crate::voice_memos::TOOL,
    crate::journal::TOOL,
    crate::habits::TOOL,
    crate::day_plan::TOOL,
    crate::read_later::TOOL,
    crate::desktop_notes::TOOL,
    crate::docs::TOOL,
    crate::kit_quick::TOOL,
    crate::loans::TOOL,
    crate::parked::TOOL,
    crate::debts::TOOL,
    crate::how_i_work::TOOL,
    crate::big_words::TOOL,
    crate::foods::TOOL,
    crate::unit_price::TOOL,
    crate::finish_together::TOOL,
    crate::printing::TOOL,
    crate::esp32::TOOL,
    crate::smart_home::TOOL,
    crate::room_camera::TOOL,
    crate::kit_dev::TOOL,
    crate::feeds::TOOL,
    crate::whatsapp_media::TOOL,
    crate::github_install::TOOL,
    crate::screenshot::TOOL,
    crate::frames::TOOL,
    crate::chess::TOOL,
    crate::call_mode::TOOL,
    crate::telephone::TOOL,
    crate::tv::TOOL,
    crate::party_guests::TOOL,
    crate::tiles::TOOL,
    crate::phone_sound::TOOL,
    crate::phone_windows::TOOL,
];

/// "What's my next lesson?", "wann ist meine nächste Stunde?": WebUntis, without the model.
static NEXT_LESSON: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
    crate::pattern::Regex::new(r"(?i)^(?:whats|what s|what is|when is|when s|whens|where is|wheres|where s|was ist|wann ist|wo ist|was hab ich|was habe ich)\s+(?:my\s+|the\s+|meine\s+|die\s+)?(?:next|nächste|naechste)\s+(?:lesson|class|period|stunde|unterrichtsstunde|schulstunde)(?:\s+(?:today|tomorrow|heute|morgen))?$|^(?:what|which)\s+(?:lesson|class)\s+(?:do i have|have i got|is)\s+next$")
        .expect("next lesson pattern")
});

async fn next_lesson(ctx: &ToolContext) -> Result<String, String> {
    let (subject, at, room) = crate::briefing::next_lesson(ctx).await.ok_or("No lesson ahead in the next three days, or WebUntis isn't set up.")?;
    let when = if at.date() == chrono::Local::now().date_naive() { format!("at {}", at.format("%H:%M")) } else { format!("on {} at {}", at.format("%A"), at.format("%H:%M")) };
    let room = if room.is_empty() { String::new() } else { format!(" in {room}") };
    Ok(say(format!("Next lesson: {subject} {when}{room}"), format!("Your next lesson is {subject} {when}{room}, Sir.")))
}

pub fn is_tool(name: &str) -> bool {
    TOOLS.contains(&name)
}

/// An order for one of the kit's features in Sir's words: the tool and its arguments. `s`: the
/// fast path's normalised phrase; `original`: the words as they were said or typed (what is
/// to be kept, a note's text, keeps its capitals and its commas).
pub fn command(s: &str, original: &str) -> Option<(&'static str, Value)> {
    let s = s.trim();
    // (An order for another PC first: "open the earth on Max's PC" is Max's PC's to carry out.
    // Then games: "whenever I start GTA, …" is a game's routine, not a whenever-rule.)
    // (The installer before the games: "how far is the download" is its own while it installs.)
    crate::fleet::command(s).map(|a| ("other_pc", a)).or_else(|| crate::github_install::command(s, original).map(|a| (crate::github_install::TOOL, a))).or_else(|| crate::kit_games::by_name(s)).or_else(|| crate::kit_games::command(s).map(|a| ("games", a)))
        .or_else(|| crate::dualboot::command(s).map(|a| (crate::dualboot::TOOL, a)))
        .or_else(|| NEXT_LESSON.is_match(s.trim_end_matches(['?', '.', '!'])).then(|| ("next_lesson", serde_json::json!({}))))
        // (The system's own orders on J.A.I.OS: "install …", "run … as root" hold any word.)
        .or_else(|| crate::os_orders::command(s, original).map(|a| (crate::os_orders::TOOL, a)))
        // ("Write me a note on my screen" before WhatsApp's "write …".)
        .or_else(|| crate::desktop_notes::command(s, original).map(|a| (crate::desktop_notes::TOOL, a)))
        .or_else(|| crate::screenshot::command(s).map(|a| (crate::screenshot::TOOL, a)))
        .or_else(|| crate::frames::command(s).map(|a| (crate::frames::TOOL, a)))
        .or_else(|| crate::brain::before_the_sound(original))
        .or_else(|| crate::journal::command(s).map(|a| (crate::journal::TOOL, a)))
        .or_else(|| crate::printer_link::command(s).map(|a| (crate::printer_link::TOOL, a)))
        .or_else(|| crate::printing::command(s, original).map(|a| (crate::printing::TOOL, a)))
        .or_else(|| crate::esp32::command(s, original).map(|a| (crate::esp32::TOOL, a)))
        .or_else(|| crate::smart_home::command(s).map(|a| (crate::smart_home::TOOL, a)))
        .or_else(|| crate::kit_notes::kept_where(s).map(|a| ("put_away", a)))
        .or_else(|| crate::parked::command(s).map(|a| (crate::parked::TOOL, a)))
        .or_else(|| crate::debts::command(original).map(|a| (crate::debts::TOOL, a)))
        .or_else(|| crate::room_camera::command(s).map(|a| (crate::room_camera::TOOL, a)))
        .or_else(|| crate::loans::command(s).map(|a| (crate::loans::TOOL, a)))
        .or_else(|| crate::how_i_work::command(s).map(|a| (crate::how_i_work::TOOL, a)))
        .or_else(|| crate::foods::command(s).map(|a| (crate::foods::TOOL, a)))
        .or_else(|| crate::news::topic(s, original).map(|a| (crate::news::TOOL, a)))
        .or_else(|| crate::unit_price::command(original).map(|a| (crate::unit_price::TOOL, a)))
        .or_else(|| crate::finish_together::command(s, original).map(|a| (crate::finish_together::TOOL, a)))
        .or_else(|| crate::drill::command(s).map(|a| (crate::drill::TOOL, a)))
        .or_else(|| crate::sing::command(s, original).map(|a| (crate::sing::TOOL, a)))
        .or_else(|| crate::animal_game::command(s).map(|a| (crate::animal_game::TOOL, a)))
        .or_else(|| crate::video_words::command(original).map(|a| (crate::video_words::TOOL, a)))
        .or_else(|| crate::interpreter::command(s).map(|a| (crate::interpreter::TOOL, a)))
        .or_else(|| crate::this_day::command(s).map(|a| (crate::this_day::TOOL, a)))
        .or_else(|| crate::cooking::command(s).map(|a| (crate::cooking::TOOL, a)))
        .or_else(|| crate::northern_lights::command(s).map(|a| (crate::northern_lights::TOOL, a)))
        .or_else(|| crate::ride_planner::command(s).map(|a| (crate::ride_planner::TOOL, a)))
        .or_else(|| crate::air::command(s).map(|a| (crate::air::TOOL, a)))
        .or_else(|| crate::place_game::command(s).map(|a| (crate::place_game::TOOL, a)))
        .or_else(|| crate::shown_picture::command(original).map(|a| (crate::shown_picture::TOOL, a)))
        .or_else(|| crate::song_quiz::command(s).map(|a| (crate::song_quiz::TOOL, a)))
        .or_else(|| crate::target_practice::command(s).map(|a| (crate::target_practice::TOOL, a)))
        .or_else(|| crate::light_pen::command(s).map(|a| (crate::light_pen::TOOL, a)))
        .or_else(|| crate::habits::command(s).map(|a| (crate::habits::TOOL, a)))
        .or_else(|| crate::day_plan::command(s).or_else(|| crate::day_plan::command(&original.to_lowercase().replace(['?', '.', '!', '\''], ""))).map(|a| (crate::day_plan::TOOL, a)))
        .or_else(|| crate::read_later::command(s).map(|a| (crate::read_later::TOOL, a)))
        .or_else(|| {
            let mut args = crate::docs::command(s)?;
            if let Some(words) = args["words"].as_str() {
                args["words"] = crate::intents::original_case(original, words).into();
            }
            Some((crate::docs::TOOL, args))
        })
        // (A coin, dice, a date sum, hex, a subnet, the clipboard's text, a password, a bill, the moon.)
        .or_else(|| crate::kit_quick::command(s, original).map(|a| (crate::kit_quick::TOOL, a)))
        // ("Send mom the last screenshot" before WhatsApp's "send mom …" takes it for a text.)
        .or_else(|| crate::whatsapp_media::command(s).map(|a| (crate::whatsapp_media::TOOL, a)))
        // (His WhatsApp: "write mom that …" before the notebook and dictation hear "write".)
        .or_else(|| crate::whatsapp_client::order(s, original))
        .or_else(|| crate::news::command(s).map(|a| (crate::news::TOOL, a)))
        .or_else(|| crate::feeds::command(s, original).map(|a| (crate::feeds::TOOL, a)))
        .or_else(|| crate::where_was_i::command(s).map(|a| ("where_was_i", a)))
        .or_else(|| crate::countdowns::command(s).map(|a| ("countdowns", a)))
        .or_else(|| crate::kit_files::command(s, original).map(|a| ("file_helper", a)))
        .or_else(|| crate::kit_desk::command(s, original).map(|a| ("desk_helper", a)))
        .or_else(|| crate::calc::equation_command(original).map(|a| ("equation", a)))
        .or_else(|| crate::commute_advisor::wear_command(s).map(|a| ("what_to_wear", a)))
        .or_else(|| crate::kit_school::grades_command(s).map(|a| ("grades", a)))
        .or_else(|| crate::kit_school::school_command(s).or_else(|| crate::kit_school::homework_command(s, original)).map(|a| ("school_day", a)))
        // (A desktop setting by its words before the PC helper's orders: "turn on night light".)
        .or_else(|| crate::pc_settings::command(s).map(|a| (crate::pc_settings::TOOL, a)))
        .or_else(|| crate::kit_pc::command(s).map(|a| ("pc_helper", a)))
        // (Git, containers and ports by voice before the code helper: "what changed since yesterday".)
        .or_else(|| crate::kit_dev::command(s).map(|a| (crate::kit_dev::TOOL, a)))
        .or_else(|| crate::kit_code::command(s).map(|a| ("code_helper", a)))
        // (After the code helper's own orders: "build my project" is one call, "fix my build" a job.)
        .or_else(|| crate::workshop::command(s, original).map(|a| (crate::workshop::TOOL, a)))
        .or_else(|| crate::kit_typing::dictation_command(s).map(|a| ("take_dictation", a)))
        .or_else(|| crate::kit_typing::snippet_command(s, original).map(|a| ("type_snippet", a)))
        .or_else(|| crate::kit_typing::keys_command(s).map(|a| ("press_keys", a)))
        // ("Write down my homework": its subject first, no note that says "my homework".)
        .or_else(|| crate::missing::command(s).filter(|a| a["tool"] == "school_day").map(|a| (crate::missing::TOOL, a)))
        .or_else(|| crate::kit_notes::notebook_command(s, original).map(|a| ("notebook", a)))
        // (Before the things he put away: "my brother's birthday is on the 20th of April".)
        .or_else(|| crate::kit_notes::birthday_command(original).map(|a| ("birthdays", a)))
        // ("My headset is on my head" is no place of a thing, and "when I take my headset off, speak over my monitors" no rule.)
        .or_else(|| crate::headset::command(s).map(|a| (crate::headset::TOOL, a)))
        .or_else(|| crate::kit_notes::place_command(s).map(|a| ("put_away", a)))
        .or_else(|| crate::kit_voice::spell_command(s, original).map(|a| ("spell_word", a)))
        .or_else(|| crate::word_lookup::command(s, original).map(|a| (crate::word_lookup::TOOL, a)))
        .or_else(|| crate::prices::command(s).map(|a| (crate::prices::TOOL, a)))
        .or_else(|| crate::kit_notes::sleep_command(s).map(|a| ("sleep_timer", a)))
        // ("When I clap twice and say party time, …", before the plain "whenever …, …".)
        .or_else(|| crate::conditions::command(original).map(|a| ("manage_stark_protocol", a)))
        .or_else(|| crate::kit_notes::rule_command(s).map(|a| ("whenever_rule", a)))
        .or_else(|| crate::kit_screen::brightness_command(s).map(|a| ("monitor_brightness", a)))
        .or_else(|| crate::kit_screen::layout_command(s).map(|a| ("desk_layout", a)))
        .or_else(|| crate::kit_screen::dashboard_command(s).map(|a| ("portrait_dashboard", a)))
        .or_else(|| crate::kit_voice::read_command(s).map(|a| ("read_aloud", a)))
        .or_else(|| crate::kit_voice::coach_command(s).map(|a| ("pronunciation_coach", a)))
        .or_else(|| crate::kit_voice::say_like_command(s).map(|a| ("say_like", a)))
        .or_else(|| crate::kit_voice::hearing_command(s).map(|a| ("hearing_log", a)))
        .or_else(|| crate::kit_voice::guest_command(s).map(|a| ("known_guest", a)))
        .or_else(|| crate::kit_insight::recap_command(s).map(|a| ("evening_recap", a)))
        .or_else(|| crate::kit_insight::doctor_command(s).map(|a| ("internet_doctor", a)))
        .or_else(|| crate::kit_insight::privacy_command(s).map(|a| ("privacy_board", a)))
        .or_else(|| crate::admin::command(s).map(|a| ("admin", a)))
        .or_else(|| crate::accounts::command(s).map(|a| ("accounts", a)))
        .or_else(|| crate::changes::command(s).map(|a| ("show_changes", a)))
        .or_else(|| crate::backups::command(s).map(|a| ("memory_backup", a)))
        .or_else(|| crate::live_subtitles::place_command(s).map(|a| ("subtitle_place", a)))
        .or_else(|| crate::block_places::command(s).map(|a| ("block_places", a)))
        .or_else(|| crate::hud_notify::command(s).map(|a| ("notification_history", a)))
        .or_else(|| crate::guardian::command(s).map(|a| ("pc_warnings", a)))
        // (Putting an order off is not asked here: `later::order` reads the whole sentence,
        // before every other rule. These are the list and the orders that drop one.)
        .or_else(|| crate::later::command(s).map(|a| (crate::later::TOOL, a)))
        // ("How much battery does my mouse have?", "does anything need charging?")
        .or_else(|| crate::batteries::command(s).map(|a| (crate::batteries::TOOL, a)))
        .or_else(|| crate::eject::command(s).map(|a| (crate::eject::TOOL, a)))
        .or_else(|| crate::qr_read::command(s).map(|a| (crate::qr_read::TOOL, a)))
        .or_else(|| crate::processor_share::command(s).map(|a| (crate::processor_share::TOOL, a)))
        .or_else(|| crate::larger_mind::command(s).map(|a| (crate::larger_mind::TOOL, a)))
        .or_else(|| crate::screen_recorder::command(s).map(|a| (crate::screen_recorder::TOOL, a)))
        .or_else(|| crate::music_memory::command(s).map(|a| (crate::music_memory::TOOL, a)))
        // ("Is <any switch of his> on?")
        .or_else(|| crate::states::command(s).map(|a| (crate::states::TOOL, a)))
        // ("Tell me a joke", "a riddle", and the answer to it.)
        .or_else(|| crate::party_games::picked(original).or_else(|| crate::light_talk::command(s)).map(|a| (crate::light_talk::TOOL, a)))
        // ("Set a timer": he asks for how long.)
        // (Not for the time of "a reminder for six: stretch", whose colon `s` has lost.)
        .or_else(|| crate::missing::command(s).filter(|a| a["tool"] != "reminders" || crate::kit_school::round_school(s, original).is_none() && (a["question"] == crate::missing::OF_WHAT || !crate::reminders::says_when(original))).map(|a| (crate::missing::TOOL, a)))
        // ("Install <anything>" after everything that knows what it installs.)
        .or_else(|| crate::github_install::by_name_alone(s, original).map(|a| (crate::github_install::TOOL, a)))
}

/// Carries out a kit tool.
pub async fn run_tool(ctx: &ToolContext, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "take_dictation" => crate::kit_typing::dictation(args),
        "type_snippet" => crate::kit_typing::snippet(ctx, args).await,
        "press_keys" => crate::kit_typing::keys(ctx, args).await,
        "notebook" if args["action"] == "list" || args["action"] == "lists" => crate::kit_notes::read_list(&ctx.widgets.widgets(), args),
        "notebook" if args["last"] == true => crate::kit_notes::last_note(ctx),
        "notebook" => {
            let said = crate::kit_notes::notebook(args)?;
            // ("Note that the maths test is on Friday" is kept as a fact: asked for as a note, it is found there.)
            let fact = args["query"].as_str().filter(|_| said.starts_with("No note about")).and_then(|q| ctx.memory.recall(Some(q), None, 1).ok()?.pop());
            Ok(fact.map_or(said, |fact| say(fact.value.clone(), format!("You told me: {}", fact.value))))
        }
        "sleep_timer" => crate::kit_notes::sleep_timer(args),
        "whenever_rule" if args["action"] == "insist" => crate::kit_notes::insist(ctx),
        "whenever_rule" => crate::kit_notes::rule(args),
        "monitor_brightness" => crate::kit_screen::brightness(args).await,
        "desk_layout" => crate::kit_screen::layout(ctx, args).await,
        "portrait_dashboard" => crate::kit_screen::dashboard(ctx, args),
        "read_aloud" => crate::kit_voice::read_aloud(ctx, args).await,
        "pronunciation_coach" => crate::kit_voice::coach(args),
        "say_like" => crate::kit_voice::say_like(args),
        "hearing_log" => crate::kit_voice::hearing(args),
        "known_guest" => crate::kit_voice::guest(ctx, args),
        "evening_recap" if args["span"].is_string() => crate::look_back::run(ctx, args).await,
        "evening_recap" => crate::kit_insight::recap(ctx).await,
        "internet_doctor" => crate::kit_insight::doctor().await,
        "privacy_board" => crate::kit_insight::privacy(ctx, args),
        "show_changes" => crate::changes::run(args),
        "memory_backup" => crate::backups::run(args).await,
        "subtitle_place" => crate::live_subtitles::place_tool(args),
        "block_places" => crate::block_places::run(args),
        "notification_history" => crate::hud_notify::run(args),
        "scheduled_order" => crate::later::run_tool(ctx, args).await,
        "games" => crate::kit_games::run(args).await,
        "next_lesson" => next_lesson(ctx).await,
        "grades" => crate::kit_school::grades(args),
        "school_day" => crate::kit_school::school(ctx, args).await,
        "pc_helper" => crate::kit_pc::run(args).await,
        "code_helper" => crate::kit_code::run(ctx, args).await,
        crate::pc_settings::TOOL => crate::pc_settings::run(args).await,
        crate::workshop::TOOL => crate::workshop::run(ctx, args).await,
        "spell_word" => crate::kit_voice::spell(args),
        crate::word_lookup::TOOL => crate::word_lookup::run(ctx, args).await,
        crate::prices::TOOL => crate::prices::run(args).await,
        "put_away" => crate::kit_notes::place(args),
        "birthdays" => crate::kit_notes::birthday(args),
        "equation" => crate::calc::equation(args),
        "what_to_wear" => crate::commute_advisor::wear(ctx, args).await,
        "accounts" => crate::accounts::run(ctx, args).await,
        "other_pc" => crate::fleet::run(ctx, args).await,
        "admin" => crate::admin::run(ctx, args),
        crate::news::TOOL => crate::news::run(ctx, args).await,
        "where_was_i" => crate::where_was_i::run(ctx, args).await,
        "countdowns" => crate::countdowns::run(args),
        "file_helper" => crate::kit_files::run(ctx, args).await,
        "desk_helper" => crate::kit_desk::run(ctx, args).await,
        "pc_warnings" => crate::guardian::run(ctx, args),
        crate::os_orders::TOOL => crate::os_orders::run(args).await,
        crate::dualboot::TOOL => crate::dualboot::run(args).await,
        crate::focus_sounds::TOOL => crate::focus_sounds::run(args),
        crate::party_lyrics::TOOL => crate::party_lyrics::run(ctx, args).await,
        crate::situations::TOOL => crate::situations::run(ctx, args).await,
        crate::youtube::TOOL => crate::youtube::run(ctx, args).await,
        crate::tones::TOOL => crate::tones::run(args),
        crate::drill::TOOL => crate::drill::run(args),
        crate::sing::TOOL => crate::sing::run(ctx, args).await,
        crate::animal_game::TOOL => crate::animal_game::run(args),
        crate::video_words::TOOL => crate::video_words::run(ctx, args).await,
        crate::interpreter::TOOL => crate::interpreter::run(args),
        crate::this_day::TOOL => crate::this_day::run(args).await,
        crate::cooking::TOOL => crate::cooking::run(args).await,
        crate::northern_lights::TOOL => crate::northern_lights::run(ctx, args).await,
        crate::ride_planner::TOOL => crate::ride_planner::run(ctx, args).await,
        crate::air::TOOL => crate::air::run(ctx, args).await,
        crate::place_game::TOOL => crate::place_game::run(ctx, args).await,
        crate::shown_picture::TOOL => crate::shown_picture::run(ctx, args).await,
        crate::song_quiz::TOOL => crate::song_quiz::run(args).await,
        crate::target_practice::TOOL => crate::target_practice::run(args),
        crate::light_pen::TOOL => crate::light_pen::run(args).await,
        crate::voice_memos::TOOL => crate::voice_memos::run(ctx, args),
        crate::journal::TOOL => crate::journal::run(args),
        crate::habits::TOOL => crate::habits::run(args),
        crate::day_plan::TOOL => crate::day_plan::run(ctx, args).await,
        crate::read_later::TOOL => crate::read_later::run(ctx, args).await,
        crate::desktop_notes::TOOL => crate::desktop_notes::run(args),
        crate::docs::TOOL => crate::docs::run(args),
        crate::telephone::TOOL => crate::telephone::run(ctx, args).await,
        crate::tv::TOOL => crate::tv::run(ctx, args).await,
        crate::party_guests::TOOL => crate::party_guests::run(ctx, args).await,
        crate::tiles::TOOL => crate::tiles::run(ctx, args).await,
        crate::phone_sound::TOOL => crate::phone_sound::run(ctx, args).await,
        crate::phone_windows::TOOL => crate::phone_windows::run(ctx, args).await,
        crate::kit_quick::TOOL => crate::kit_quick::run(&crate::kit_quick::with_his_alarm(ctx, args)).await,
        crate::loans::TOOL => crate::loans::run(args),
        crate::parked::TOOL => crate::parked::run(ctx, args).await,
        crate::debts::TOOL => crate::debts::run(args),
        crate::how_i_work::TOOL => crate::how_i_work::run(ctx, args),
        crate::big_words::TOOL => crate::big_words::run(args),
        crate::foods::TOOL => crate::foods::run(ctx, args).await,
        crate::unit_price::TOOL => crate::unit_price::run(args),
        crate::finish_together::TOOL => crate::finish_together::run(&ctx.reminders, args),
        crate::printing::TOOL => crate::printing::run(args).await,
        crate::esp32::TOOL => crate::esp_desk::run(ctx, args).await,
        crate::smart_home::TOOL => crate::smart_home::run(ctx.pim.config().vault(), args).await,
        crate::room_camera::TOOL => crate::room_camera::run(ctx, args).await,
        crate::whatsapp_media::TOOL => crate::whatsapp_media::run(ctx, args).await,
        crate::kit_dev::TOOL => crate::kit_dev::run(ctx, args).await,
        crate::feeds::TOOL => crate::feeds::run(args).await,
        crate::github_install::TOOL => crate::github_install::tool(args).await,
        crate::screenshot::TOOL => crate::screenshot::run(ctx, args).await,
        crate::frames::TOOL => crate::frames::run(ctx, args).await,
        crate::chess::TOOL => crate::chess::run(args).await,
        crate::call_mode::TOOL => crate::call_mode::run(ctx, args).await,
        crate::states::TOOL => crate::states::run(ctx, args).await,
        crate::missing::TOOL => crate::missing::run(args),
        crate::light_talk::TOOL => crate::light_talk::run(args),
        crate::batteries::TOOL => crate::batteries::run(args).await,
        crate::eject::TOOL => crate::eject::run(ctx, args).await,
        crate::headset::TOOL => crate::headset::run(ctx, args).await,
        crate::qr_read::TOOL => crate::qr_read::run(ctx, args).await,
        crate::processor_share::TOOL => crate::processor_share::run(ctx, args).await,
        crate::larger_mind::TOOL => crate::larger_mind::run(ctx, args).await,
        crate::screen_recorder::TOOL => crate::screen_recorder::run(ctx, args).await,
        crate::music_memory::TOOL => crate::music_memory::run(ctx, args).await,
        crate::printer_link::TOOL => crate::printer_link::run(ctx, args).await,
        other => Err(format!("The kit has no tool called '{other}'.")),
    }
}

/// Whether a call only looks (a question may ask for it) and stays inside J.A.I. (a silent
/// scripted session may carry it out): the reading actions, and what only opens a block of
/// his own or keeps a line in his own store.
pub fn only_looks(name: &str, args: &Value) -> bool {
    let action = args["action"].as_str().unwrap_or("");
    is_tool(name)
        && (matches!(action, "show" | "list" | "lists" | "status" | "check" | "report")
            || matches!(name, "evening_recap" | "internet_doctor" | "show_changes" | "hearing_log" | "next_lesson" | "spell_word" | crate::word_lookup::TOOL | crate::place_game::TOOL | crate::air::TOOL | crate::cooking::TOOL | crate::northern_lights::TOOL | crate::this_day::TOOL | crate::video_words::TOOL | crate::shown_picture::TOOL | crate::prices::TOOL | "equation" | "what_to_wear" | crate::news::TOOL)
            || (matches!(name, "put_away" | "birthdays") && matches!(action, "where" | "when" | "coming"))
            || (name == "games" && matches!(action, "playtime" | "last_played" | "craft" | "news" | "free" | "vram" | "download" | "routines" | "unplayed" | "wishlist" | "linux"))
            || (name == "games" && action == "mods" && crate::mc_mods::only_looks(args))
            || (name == crate::ride_planner::TOOL && matches!(action, "plan" | "another"))
            || (name == "grades" && action == "need")
            || (name == "notification_history" && matches!(action, "read" | "last"))
            || (name == "school_day" && crate::kit_school::school_only_looks(args))
            || (name == "pc_helper" && crate::kit_pc::only_looks(args))
            || (name == "file_helper" && crate::kit_files::only_looks(args))
            || (name == "desk_helper" && crate::kit_desk::only_looks(args))
            || (name == crate::os_orders::TOOL && crate::os_orders::only_looks(args))
            || (name == crate::dualboot::TOOL && crate::dualboot::only_looks(args))
            || (name == crate::larger_mind::TOOL && matches!(args["use"].as_str(), Some("status" | "better")))
            || (name == crate::telephone::TOOL && crate::telephone::only_looks(args))
            || (name == crate::tv::TOOL && crate::tv::only_looks(args))
            || (name == crate::party_guests::TOOL && matches!(action, "whose" | "list" | "pictures" | "quiz_score"))
            || (name == crate::voice_memos::TOOL && matches!(action, "count" | "words"))
            || (name == crate::screen_recorder::TOOL && (matches!(action, "folder" | "pause") || action == "trash" && args["confirmed"] != true))
            || (name == crate::music_memory::TOOL && (matches!(action, "last" | "count" | "first_heard" | "last_heard" | "top" | "heard" | "time" | "never_list" | "have") || action == "forget" && args["confirmed"] != true))
            // ("What is SOS in Morse?", "what does dot dot dot mean?" are answered in beeps and words.)
            || (name == crate::tones::TOOL && matches!(action, "morse" | "decode"))
            || (name == crate::journal::TOOL && matches!(action, "day" | "week"))
            || (name == crate::habits::TOOL && matches!(action, "streak" | "streaks"))
            || (name == crate::day_plan::TOOL && matches!(action, "plan" | "today" | "next"))
            || (name == crate::finish_together::TOOL && action == "plan")
            || (name == crate::printing::TOOL && crate::printing::only_looks(action))
            || (name == crate::esp32::TOOL && crate::esp32::only_looks(action))
            || (name == crate::printer_link::TOOL && crate::printer_link::only_looks(action))
            || (matches!(name, crate::smart_home::TOOL | crate::room_camera::TOOL) && action == "setup")
            || (name == crate::room_camera::TOOL && (matches!(action, "describe" | "recall" | "fingers" | "holding" | "look" | "people" | "history" | "gesture_list" | "hand" | "reps") || action == "game" && args["score"] == true))
            || (name == crate::party_lyrics::TOOL && action == "export_status")
            || (name == crate::loans::TOOL && action == "history")
            || (name == crate::parked::TOOL && action == "where")
            || (name == crate::debts::TOOL && matches!(action, "list" | "one"))
            || (name == crate::call_mode::TOOL && args["who"] == true)
            || (name == crate::target_practice::TOOL && action == "best")
            || matches!(name, crate::how_i_work::TOOL | crate::foods::TOOL | crate::unit_price::TOOL | crate::docs::TOOL | crate::frames::TOOL | crate::missing::TOOL | crate::light_talk::TOOL | crate::batteries::TOOL | crate::qr_read::TOOL)
            // (An order that looks first how things stand is one all the same: `toggles`.)
            || (name == crate::states::TOOL && args["choose"].is_null())
            || (name == crate::chess::TOOL && matches!(action, "hint" | "idea" | "turn" | "elo" | "review" | "stands" | "opening" | "puzzle" | "solution" | "puzzle_rating"))
            || (name == crate::kit_quick::TOOL && crate::kit_quick::only_looks(args))
            || (name == crate::whatsapp_media::TOOL && matches!(action, "show" | "read"))
            || (name == "code_helper" && crate::kit_code::only_looks(args))
            || (name == crate::kit_dev::TOOL && crate::kit_dev::only_looks(args))
            || (name == crate::feeds::TOOL && crate::feeds::only_looks(args))
            || (name == crate::pc_settings::TOOL && crate::pc_settings::only_looks(args))
            || (name == crate::workshop::TOOL && crate::workshop::only_looks(args)))
}

/// "What do I need in the next test to get 12 points in maths?" was read right and then left undone, a
/// question that seemed to want something done (2026-12-29): what the changes page offers as a question is
/// answered as one.
#[cfg(test)]
#[test]
fn no_question_on_the_changes_page_is_left_undone() {
    let quoted = |text: &str| text.split(['“', '"']).skip(1).map(|part| part.split(['”', '"']).next().unwrap_or("").to_string()).collect::<Vec<_>>();
    let said = crate::changes::EXPLANATIONS.iter().flat_map(|e| e.say.iter().map(|say| say.trim_start_matches("Jay, ").to_string()));
    let shown = crate::changes::RELEASES.iter().flat_map(|day| day.entries.iter()).flat_map(|entry| quoted(entry.what));
    let undone: Vec<String> = said
        .chain(shown)
        // (Asked so, the orb is told of and not switched: what the guard is for.)
        .filter(|text| text.ends_with('?') && text != "Are you in orb mode?")
        .filter(|text| (crate::brain::another_way(text).is_some() || crate::brain::fast_as_said(text).is_some()) && crate::phrasings::route(text).is_none() && crate::intents::live_info_query(text).is_none())
        .collect();
    assert!(undone.is_empty(), "{}", undone.join("\n"));
}

pub fn stays_inside(name: &str, args: &Value) -> bool {
    let action = args["action"].as_str().unwrap_or("");
    // (An order put off is a line in his own store; what it does when it falls due goes
    // through this same door, call by call.)
    only_looks(name, args)
        || matches!(name, crate::loans::TOOL | crate::debts::TOOL)
        || (name == crate::parked::TOOL && action != "way")
        || (name == crate::printing::TOOL && matches!(action, "set_spool" | "used"))
        || (name == crate::esp32::TOOL && matches!(action, "select" | "port" | "add" | "omit" | "pin" | "disconnect"))
        || (name == "games" && matches!(action, "after" | "routine" | "forget_routine" | "bedtime" | "play_limit" | "watch_download"))
        || matches!(name, "countdowns" | "notebook" | "privacy_board" | "pronunciation_coach" | "say_like" | "known_guest" | "subtitle_place" | "block_places" | "notification_history" | "scheduled_order" | "grades" | "put_away" | "birthdays" | crate::focus_sounds::TOOL | crate::tones::TOOL | crate::drill::TOOL | crate::song_quiz::TOOL | crate::sing::TOOL | crate::animal_game::TOOL | crate::interpreter::TOOL | crate::shown_picture::TOOL | crate::voice_memos::TOOL | crate::journal::TOOL | crate::habits::TOOL | crate::desktop_notes::TOOL | crate::chess::TOOL | crate::target_practice::TOOL | crate::light_pen::TOOL)
        || (name == crate::day_plan::TOOL && action == "accept")
        || (name == crate::read_later::TOOL && matches!(action, "save" | "remove" | "clear"))
        || (name == "accounts" && action == "close")
        || name == "admin"
        || (name == "school_day" && matches!(action, "teach_pack" | "homework_done" | "homework_open" | "homework_add" | "homework_drop" | "homework_back")) || (matches!(name, "type_snippet" | "whenever_rule" | "desk_layout") && matches!(action, "save" | "add" | "delete" | "remove" | "back" | "insist"))
}

/// Tools that press keys or type in the app in front, or answer aloud about who is in the
/// room: without his name they are carried out for no one (`ears::classify_addressee`).
pub fn acts_for_whoever_speaks(name: &str) -> bool {
    matches!(name, "press_keys" | "type_snippet" | "take_dictation" | "read_aloud" | "known_guest" | "file_helper" | "where_was_i" | crate::smart_home::TOOL | crate::room_camera::TOOL | crate::screen_recorder::TOOL)
}

/// A tool's answer: what stands in the chat, and the one line he says.
/// (Without a text of its own the chat shows what is said.)
pub fn say(display: impl AsRef<str>, spoken: impl AsRef<str>) -> String {
    let (display, spoken) = (display.as_ref(), spoken.as_ref());
    crate::features::spoken(if display.is_empty() { spoken } else { display }, spoken)
}

// ------------------------------------------------------------------------- the store ----

/// The memory database (None: a scripted session or a test, kept in memory only).
static DB: Mutex<Option<String>> = Mutex::new(None);
/// What is kept without a database: (kind, key, value, when).
static MEMORY: Mutex<Vec<(String, String, Value, String)>> = Mutex::new(Vec::new());

/// The line to the store that he reads over, and to which file. (Opened anew for each look it took more than half of the time he needs
/// to read a sentence, several looks each: measured 2027-01-02.)
static READER: Mutex<Option<(String, rusqlite::Connection)>> = Mutex::new(None);

/// What `read` finds in the store. (Read only: looking makes no table.)
fn reading<T>(db: &str, read: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>) -> Option<T> {
    let mut held = lock(&READER);
    if held.as_ref().is_none_or(|(of, _)| of != db) {
        *held = Some((db.to_string(), rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?));
    }
    read(&held.as_ref()?.1).ok()
}

/// Where the kit keeps things. Not called in a scripted session.
pub fn set_db(path: &str) {
    *lock(&DB) = Some(path.to_string());
    *lock(&READER) = None;
}

fn open(db: &str) -> rusqlite::Result<rusqlite::Connection> {
    let conn = rusqlite::Connection::open(db)?;
    conn.execute_batch("CREATE TABLE IF NOT EXISTS kit_store (kind TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL, at TEXT NOT NULL, PRIMARY KEY (kind, key));")?;
    Ok(conn)
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f").to_string()
}

/// Keeps `value` under `kind` / `key` (replacing what was there).
pub fn put(kind: &str, key: &str, value: &Value) -> Result<(), String> {
    match lock(&DB).clone() {
        Some(db) => open(&db)
            .and_then(|conn| {
                conn.execute(
                    "INSERT INTO kit_store (kind, key, value, at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(kind, key) DO UPDATE SET value = ?3, at = ?4",
                    rusqlite::params![kind, key, value.to_string(), now()],
                )
            })
            .map(|_| ())
            .map_err(|e| format!("It could not be written down: {e}")),
        None => {
            let mut memory = lock(&MEMORY);
            memory.retain(|(k, id, _, _)| !(k == kind && id == key));
            memory.push((kind.to_string(), key.to_string(), value.clone(), now()));
            Ok(())
        }
    }
}

/// Everything kept under `kind`, oldest first: (key, value, when it was kept).
pub fn list(kind: &str) -> Vec<(String, Value, String)> {
    match lock(&DB).clone() {
        Some(db) => {
            let rows = reading(&db, |conn| {
                let mut rows = conn.prepare_cached("SELECT key, value, at FROM kit_store WHERE kind = ?1 ORDER BY at")?;
                let read = rows.query_map([kind], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
                Ok(read.flatten().collect::<Vec<_>>())
            });
            rows.into_iter().flatten().filter_map(|(key, value, at)| Some((key, serde_json::from_str(&value).ok()?, at))).collect()
        }
        None => lock(&MEMORY).iter().filter(|(k, _, _, _)| k == kind).map(|(_, key, value, at)| (key.clone(), value.clone(), at.clone())).collect(),
    }
}

pub fn get(kind: &str, key: &str) -> Option<Value> {
    match lock(&DB).clone() {
        Some(db) => {
            let value: String = reading(&db, |conn| conn.prepare_cached("SELECT value FROM kit_store WHERE kind = ?1 AND key = ?2")?.query_row([kind, key], |r| r.get(0)))?;
            serde_json::from_str(&value).ok()
        }
        None => lock(&MEMORY).iter().find(|(k, id, _, _)| k == kind && id == key).map(|(_, _, value, _)| value.clone()),
    }
}

/// Removes one entry; whether it was there.
pub fn remove(kind: &str, key: &str) -> bool {
    match lock(&DB).clone() {
        Some(db) => open(&db).and_then(|conn| conn.execute("DELETE FROM kit_store WHERE kind = ?1 AND key = ?2", rusqlite::params![kind, key])).is_ok_and(|n| n > 0),
        None => {
            let mut memory = lock(&MEMORY);
            let before = memory.len();
            memory.retain(|(k, id, _, _)| !(k == kind && id == key));
            memory.len() != before
        }
    }
}

/// Removes everything kept under `kind`; how much it was.
pub fn clear(kind: &str) -> usize {
    match lock(&DB).clone() {
        Some(db) => open(&db).and_then(|conn| conn.execute("DELETE FROM kit_store WHERE kind = ?1", [kind])).unwrap_or(0),
        None => {
            let mut memory = lock(&MEMORY);
            let before = memory.len();
            memory.retain(|(k, _, _, _)| k != kind);
            before - memory.len()
        }
    }
}

/// A key that sorts by time and is never used twice.
pub fn stamp() -> String {
    static LAST: Mutex<i64> = Mutex::new(0);
    let mut last = lock(&LAST);
    *last = chrono::Local::now().timestamp_millis().max(*last + 1);
    last.to_string()
}

#[cfg(test)]
pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    let guard = lock(&ONE);
    *lock(&DB) = None;
    lock(&MEMORY).clear();
    // (A board left open by the test before: "undo that" was a move.)
    crate::chess::close();
    guard
}

// ------------------------------------------------------------------- blocks of plain text ----

struct TextBlock {
    id: String,
    title: String,
    text: String,
    size: [f32; 2],
}

static BLOCKS: Mutex<Vec<TextBlock>> = Mutex::new(Vec::new());

/// Opens a block of plain text on the board (or gives the one that is up its new text).
pub fn show_text(id: &str, title: &str, text: &str, size: [f32; 2]) {
    let mut blocks = lock(&BLOCKS);
    match blocks.iter_mut().find(|b| b.id == id) {
        Some(block) => (block.title, block.text) = (title.to_string(), text.to_string()),
        None => blocks.push(TextBlock { id: id.to_string(), title: title.to_string(), text: text.to_string(), size }),
    }
    drop(blocks);
    crate::hud_dock::cancel_close(id);
    crate::gui::refresh();
}

/// Whether one of the kit's text blocks is up.
pub fn text_is_up(id: &str) -> bool {
    lock(&BLOCKS).iter().any(|b| b.id == id)
}

pub fn close_text(id: &str) {
    lock(&BLOCKS).retain(|b| b.id != id);
    crate::hud_dock::forget(id);
}

/// Draws the kit's blocks (each HUD frame).
pub fn show(ctx: &eframe::egui::Context) {
    let open: Vec<(String, String, String, [f32; 2])> = lock(&BLOCKS).iter().map(|b| (b.id.clone(), b.title.clone(), b.text.clone(), b.size)).collect();
    for (id, title, text, size) in open {
        if crate::gui::text_block(ctx, &id, &title, size, &text) {
            close_text(&id);
            crate::desktop_notes::closed(&id);
        }
    }
    crate::kit_voice::show(ctx);
    crate::kit_insight::show(ctx);
    crate::changes::show(ctx);
    crate::chess_board::show(ctx);
    // (These lie over the PC's own screens.)
    if !crate::gui::far::far() {
        crate::gui_target_practice::show(ctx);
        crate::gui_light_pen::show(ctx);
        crate::dark_screens::show(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_line_he_reads_over_sees_what_is_written_later() {
        let at = |name: &str| std::env::temp_dir().join(format!("jai-kit-{}-{name}.db", std::process::id())).to_string_lossy().into_owned();
        let (one, other) = (at("one"), at("other"));
        let value = |db: &str| reading(db, |conn| conn.prepare_cached("SELECT value FROM kit_store WHERE kind = 'k'")?.query_row([], |r| r.get::<_, String>(0)));
        assert_eq!(value(&one), None, "no file, no table");
        let keeps = |db: &str, value: &str| open(db).unwrap().execute("INSERT OR REPLACE INTO kit_store (kind, key, value, at) VALUES ('k', 'a', ?1, '')", [value]).unwrap();
        keeps(&one, "1");
        assert_eq!(value(&one).as_deref(), Some("1"));
        keeps(&one, "2");
        assert_eq!(value(&one).as_deref(), Some("2"));
        keeps(&other, "3");
        assert_eq!((value(&other).as_deref(), value(&one).as_deref()), (Some("3"), Some("2")));
        *lock(&READER) = None;
        for db in [one, other] {
            let _ = std::fs::remove_file(db);
        }
    }

    #[test]
    fn the_store_keeps_replaces_lists_and_forgets() {
        let _one = test_lock();
        assert!(list("note").is_empty());
        put("note", "1", &json!({"text": "milk"})).unwrap();
        put("note", "2", &json!({"text": "bread"})).unwrap();
        put("snippet", "address", &json!({"text": "12 Example Road"})).unwrap();
        assert_eq!(list("note").iter().map(|(k, v, _)| (k.as_str(), v["text"].as_str().unwrap_or(""))).collect::<Vec<_>>(), [("1", "milk"), ("2", "bread")]);
        put("note", "1", &json!({"text": "oat milk"})).unwrap();
        assert_eq!(get("note", "1"), Some(json!({"text": "oat milk"})));
        assert_eq!(list("note").len(), 2, "replaced, not added");
        assert!(remove("note", "2") && !remove("note", "2"));
        assert_eq!(clear("note"), 1);
        assert_eq!(list("snippet").len(), 1, "another kind is left alone");
        let (a, b) = (stamp(), stamp());
        assert!(a < b, "stamps sort by time and are never the same");
    }

    #[test]
    fn the_store_survives_the_database() {
        let _one = test_lock();
        let dir = std::env::temp_dir().join(format!("jai-kit-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("kit.db").to_string_lossy().to_string();
        set_db(&db);
        assert!(list("rule").is_empty(), "a database without the table reads as nothing kept");
        put("rule", "a", &json!({"when": "minecraft starts"})).unwrap();
        put("rule", "b", &json!({"when": "discord closes"})).unwrap();
        assert_eq!(list("rule").len(), 2);
        assert!(remove("rule", "a"));
        assert_eq!(list("rule").iter().map(|(k, _, _)| k.clone()).collect::<Vec<_>>(), ["b"]);
        assert_eq!(clear("rule"), 1);
        *lock(&DB) = None;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_tool_of_the_kit_has_a_name_and_only_reading_ones_answer_questions() {
        assert!(TOOLS.iter().all(|t| is_tool(t)) && !is_tool("open_application"));
        assert!(only_looks("notebook", &json!({"action": "show"})) && !only_looks("notebook", &json!({"action": "add", "text": "x"})));
        assert!(only_looks("sleep_timer", &json!({"action": "status"})) && !only_looks("sleep_timer", &json!({"action": "set", "minutes": 30})));
        assert!(only_looks("room_camera", &json!({"action": "game", "score": true})) && !only_looks("room_camera", &json!({"action": "game"})));
        assert!(stays_inside("notebook", &json!({"action": "add"})) && !stays_inside("press_keys", &json!({"keys": "next_tab"})) && !stays_inside("monitor_brightness", &json!({"level": 40})));
    }
}
