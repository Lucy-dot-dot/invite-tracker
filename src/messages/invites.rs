use serenity::all::audit_log::Action;
use serenity::all::{
    AuditLogEntry, CreateEmbed, CreateEmbedAuthor, CreateMessage, InviteCreateEvent, Member,
    MemberAction, User, UserId,
};
use time::OffsetDateTime;

use crate::datastructures::UsedInvite;
use crate::messages::colours::*;
use crate::messages::format_time::format_time_diff;
use crate::messages::utils::{build_embed_author_admin, format_user, get_reason};
use crate::plural;

pub fn build_join_message(
    new_member: &Member,
    join_amount: i32,
    last_known_join: i64,
    used_invite: Option<&UsedInvite>,
) -> CreateMessage<'static> {
    let user_id = new_member.user.id.get();
    let account_created = new_member.user.id.created_at().unix_timestamp();
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let account_age = now - account_created;

    let account_created_ago_string = format_time_diff(account_age as u64, 2);

    // Suspicious-join indicators. Each pushes a human-readable reason; if any are present the
    // embed is recoloured amber and a "Suspicious" field is added so it stands out in the log.
    const NEW_ACCOUNT_THRESHOLD_SECS: i64 = 48 * 60 * 60;
    let mut suspicions: Vec<String> = Vec::new();
    if account_age < NEW_ACCOUNT_THRESHOLD_SECS {
        suspicions.push(format!(
            "- Account younger than 48h ({})",
            format_time_diff(account_age as u64, 2)
        ));
    }
    if let Some(until) = new_member.unusual_dm_activity_until {
        if until.unix_timestamp() > now {
            let until_ts = until.unix_timestamp();
            suspicions.push(format!(
                "- Unusual DM activity flagged (until <t:{until_ts}:R>)"
            ));
        }
    }

    if new_member.user.bot() {
        suspicions.push("- User is a bot 🤖".to_string());
    }

    if new_member.user.avatar.is_none() {
        suspicions.push("- No avatar set".to_string());
    }

    if new_member.user.global_name.is_none() {
        suspicions.push("- No display name set".to_string());
    }
    let is_suspicious = !suspicions.is_empty();

    // Only meaningful on a rejoin: on a first-time join prev_last_join == now, which would
    // misleadingly render as "just now".
    let last_known_join_line = if join_amount > 0 {
        format!("\n*Last known join <t:{last_known_join}:R>*")
    } else {
        String::new()
    };

    let invite_info = match used_invite {
        Some(inv) => format!(
            "- **Code:** `{code}` ({n_uses} use{s})\n\
             - **By** <@{inviter_id}> ({inviter_name}) <t:{invite_created}:R>\n",
            code = inv.code,
            inviter_id = inv.inviter_id,
            inviter_name = inv.inviter_name,
            invite_created = inv.created_at,
            n_uses = inv.uses,
            s = plural!(inv.uses)
        ),
        None => "*Could not determine which invite was used.*".to_string(),
    };

    let username = &new_member.user.name;
    // `<@id>` renders as a real, clickable user ping (right-click -> ban), not just plain text.
    let embed_description = format!(
        "<@{user_id}> ({username})\
        {last_known_join_line}\n\n\
         **Account created:**\n\
         <t:{account_created}:f>\n\
         *(`{account_created_ago_string}` at time of joining)*\n\n\
         **Invite Info:**\n\
         {invite_info}",
    );

    let avatar_url = new_member.face();
    let embed_author = CreateEmbedAuthor::new(username.to_string()).icon_url(avatar_url.clone());

    let mut embed = CreateEmbed::new()
        .author(embed_author)
        .title(if is_suspicious {
            "⚠️MEMBER JOINED"
        } else {
            "MEMBER JOINED"
        })
        .color(if is_suspicious {
            DANGER_COLOUR
        } else {
            POSITIVE_COLOUR
        })
        .description(embed_description)
        .thumbnail(avatar_url, None)
        .field("Display Name", new_member.display_name().to_string(), true);

    if let Some(joined_at) = new_member.joined_at {
        embed = embed.timestamp(joined_at);
    }

    if join_amount > 0 {
        embed = embed.field("Rejoins", join_amount.to_string(), true);
    }

    if is_suspicious {
        embed = embed.field("⚠️Suspicions:", suspicions.join("\n"), false);
    }

    CreateMessage::new().embed(embed)
}

pub fn build_leave_message(
    user: &User,
    last_join: Option<i64>,
    join_amount: Option<i32>,
    message_count: Option<u32>,
    admin: Option<User>,
    entry: Option<AuditLogEntry>,
) -> CreateMessage<'static> {
    let user_id = user.id.get();
    let username = &user.name;

    let (title, event_string) = if let Some(entry) = &entry {
        let event_type = match entry.action {
            Action::Member(MemberAction::BanAdd) => "Banned",
            Action::Member(MemberAction::Kick) => "Kicked",
            _ => "Kicked",
        };

        let user_id = entry.user_id.unwrap_or(UserId::new(0));

        let reason = get_reason(&entry.reason);

        let admin_string = format_user(&admin, user_id);

        let event_string = format!(
            "\n\n**{event_type} by ** {admin_string}\n\
             **Reason:** {reason}"
        );

        let title = format!("MEMBER {}", event_type.to_uppercase());

        (title, event_string)
    } else {
        ("MEMBER LEFT".to_string(), String::new())
    };

    let membership = match last_join {
        Some(ts) => {
            let now = OffsetDateTime::now_utc().unix_timestamp();
            let formatted_member_age = format_time_diff((now - ts) as u64, 2);
            format!(
                "**Joined:** <t:{ts}:f>\n\
                **Was member for:** `{formatted_member_age}`"
            )
        }
        None => "*no join record found.*".to_string(),
    };

    let message_count = if let Some(message_count) = message_count
        && message_count > 0
    {
        format!(
            "\n**Sent** {message_count} **message{}**",
            if message_count == 1 { "" } else { "s" }
        )
    } else {
        String::new()
    };

    let leave_count = if let Some(join_amount) = join_amount
        && join_amount > 0
    {
        format!(
            "\n**Previously left** {join_amount} **time{}**",
            plural!(join_amount)
        )
    } else {
        String::new()
    };

    let embed_description = format!(
        "<@{user_id}> ({username})\
        {event_string}\n\n\
        {membership}{message_count}{leave_count}",
    );

    let avatar_url = user.face();
    let user_id = user.id;
    let user = Some(user.clone());
    let embed_author = build_embed_author_admin(&user, user_id, &admin);

    let mut embed = CreateEmbed::new()
        .author(embed_author)
        .title(title)
        .color(NEGATIVE_COLOUR)
        .description(embed_description)
        .thumbnail(avatar_url, None);

    if let Some(entry) = entry {
        embed = embed.timestamp(entry.id.created_at());
    }

    CreateMessage::new().embed(embed)
}

pub fn build_invite_message(data: &InviteCreateEvent) -> CreateMessage<'static> {
    let (inviter_id, inviter_name, avatar_url) = match &data.inviter {
        Some(user) => (user.id.get(), user.name.to_string(), Some(user.face())),
        None => (0, "unknown".to_string(), None),
    };

    let created = data.created_at.unix_timestamp();
    let expiry = if data.max_age == 0 {
        "**∞**".to_string()
    } else {
        let expires_at = created + data.max_age as i64;
        format!(
            "`{duration}`\n\
                **Expires:** <t:{expires_at}:R>",
            duration = format_time_diff(data.max_age as u64, 2)
        )
    };
    let max_uses = if data.max_uses == 0 {
        "**∞**".to_string()
    } else {
        data.max_uses.to_string()
    };

    let embed_description = format!(
        "<@{inviter_id}> ({inviter_name})\n\n\
         **Code:** `{code}`\n\
         **Max uses:** {max_uses}\n\
         **Duration:** {expiry}",
        code = data.code,
    );

    let mut embed_author = CreateEmbedAuthor::new(inviter_name);
    if let Some(url) = &avatar_url {
        embed_author = embed_author.icon_url(url.clone());
    }

    let mut embed = CreateEmbed::new()
        .author(embed_author)
        .title("INVITE CREATED")
        .color(NEUTRAL_ACTION_COLOUR)
        .description(embed_description)
        .timestamp(data.created_at);
    if let Some(url) = &avatar_url {
        embed = embed.thumbnail(url.clone(), None);
    }

    CreateMessage::new().embed(embed)
}
