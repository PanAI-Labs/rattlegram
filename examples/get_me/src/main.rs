//! Milestone 2: call `getMe` through a local Bot API server.
//!
//! Reads the token from `BOT_TOKEN`, and the server from `BOT_API_HOST` (default 127.0.0.1)
//! and `BOT_API_PORT` (default 8081). Prints the bot's user, or the error and exits with 1.
//! Gives up if the server sends nothing for 60 seconds.

use std::env;
use std::process;
use std::time::Duration;

use client::{Bot, Error, DEFAULT_PORT};

fn main() {
    let token = match env::var("BOT_TOKEN") {
        Ok(token) => token,
        Err(_) => {
            eprintln!("set BOT_TOKEN to your bot's token, from @BotFather");
            process::exit(2);
        }
    };
    let host = match env::var("BOT_API_HOST") {
        Ok(host) => host,
        Err(_) => "127.0.0.1".to_string(),
    };
    let port = match env::var("BOT_API_PORT") {
        Ok(text) => match text.parse::<u16>() {
            Ok(port) => port,
            Err(_) => {
                eprintln!("BOT_API_PORT is not a port number: {}", text);
                process::exit(2);
            }
        },
        Err(_) => DEFAULT_PORT,
    };
    let mut bot = match Bot::with_server(&token, &host, port) {
        Some(bot) => bot,
        None => {
            eprintln!("BOT_TOKEN has characters that no Bot API token has");
            process::exit(2);
        }
    };
    // Fail instead of hanging if the server never answers. The first call can take a while,
    // since the server logs the bot in to Telegram then.
    bot.set_timeout(Some(Duration::from_secs(60)));
    match bot.get_me() {
        Ok(me) => {
            println!("id:         {}", me.id);
            println!("first_name: {}", me.first_name);
            match me.username {
                Some(username) => println!("username:   @{}", username),
                None => println!("username:   (none)"),
            }
            println!("is_bot:     {}", me.is_bot);
            if let Some(can) = me.can_join_groups {
                println!("can_join_groups: {}", can);
            }
            if let Some(can) = me.can_read_all_group_messages {
                println!("can_read_all_group_messages: {}", can);
            }
            if let Some(can) = me.supports_inline_queries {
                println!("supports_inline_queries: {}", can);
            }
        }
        Err(Error::Http(e)) => {
            eprintln!("could not reach the Bot API server at {}:{}: {}", host, port, e);
            eprintln!("is telegram-bot-api running? See README.md, \"Running a local Bot API server\".");
            process::exit(1);
        }
        Err(e) => {
            eprintln!("getMe failed: {}", e);
            process::exit(1);
        }
    }
}
