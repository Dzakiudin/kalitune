//! Kerangka aplikasi: rute `/` (daftar lagu), `/latihan/:id`, `/studio`, dan `/studio/:id`.

use leptos::prelude::*;
use leptos_router::components::{A, Route, Router, Routes};
use leptos_router::hooks::use_location;
use leptos_router::path;

use crate::{
    api,
    errors::{ApiError, user_message},
    fmt::bilah_label,
    i18n::{LangCtx, LangPicker, Str, use_lang},
    live::{ListNotice, LiveCtx, LiveListener, is_studio_path},
    practice::PracticePage,
    studio::{StudioEditor, StudioHome},
};

/// Pesan galat + tombol "Coba lagi" / "Try again".
pub(crate) fn error_view(e: ApiError, retry: RwSignal<u32>) -> impl IntoView + use<> {
    let lang = use_lang();
    view! {
        <div class="state">
            <p>{move || user_message(lang.get(), &e)}</p>
            <button class="btn" on:click=move |_| retry.update(|n| *n += 1)>
                {move || lang.get().t(Str::TryAgain)}
            </button>
        </div>
    }
}

#[component]
pub fn App() -> impl IntoView {
    let lang = LangCtx::init();
    provide_context(lang);
    let live = LiveCtx::new();
    provide_context(live);
    view! {
        <Router>
            <LiveGate/>
            <Routes fallback=|| view! { <NotFound/> }>
                <Route path=path!("/") view=SongList/>
                <Route path=path!("/latihan/:id") view=PracticePage/>
                <Route path=path!("/studio") view=StudioHome/>
                <Route path=path!("/studio/:id") view=StudioEditor/>
            </Routes>
        </Router>
    }
}

/// Pasang `LiveListener` sekali di `App` untuk semua rute non-Studio.
#[component]
fn LiveGate() -> impl IntoView {
    let location = use_location();
    let active = Memo::new(move |_| !is_studio_path(&location.pathname.get()));
    view! {
        <Show when=move || active.get()>
            <LiveListener/>
        </Show>
    }
}

#[component]
fn NotFound() -> impl IntoView {
    let lang = use_lang();
    view! {
        <header class="bar"><h1>"KaliTune"</h1></header>
        <main class="wrap state">
            <p>{move || lang.get().t(Str::PageNotFound)}</p>
            <A href="/" attr:class="btn">{move || lang.get().t(Str::Back)}</A>
        </main>
    }
}

#[component]
fn SongList() -> impl IntoView {
    let lang = use_lang();
    let live = expect_context::<LiveCtx>();
    let attempt = RwSignal::new(0u32);
    let songs = LocalResource::new(move || {
        attempt.get();
        live.list_tick.get();
        api::list_songs()
    });
    // Pesan sementara (mis. lagu dihapus di laptop) hilang pada navigasi berikutnya.
    on_cleanup(move || {
        live.list_notice.set(None);
    });

    view! {
        <header class="bar home-bar">
            <h1>"KaliTune"</h1>
            <LangPicker/>
        </header>
        <main class="wrap">
            {move || {
                live.list_notice.get().map(|notice| {
                    let key = match notice {
                        ListNotice::DeletedOnLaptop => Str::DeletedOnLaptop,
                    };
                    view! {
                        <div class="live-notice" role="status">{move || lang.get().t(key)}</div>
                    }
                })
            }}
            <Suspense fallback=move || view! { <div class="state">{move || lang.get().t(Str::LoadingSongs)}</div> }>
                {move || {
                    songs.get().map(|res| match res {
                        Ok(list) if list.is_empty() => view! {
                            <div class="state"><p>{move || lang.get().t(Str::NoSongsYet)}</p></div>
                        }.into_any(),
                        Ok(list) => view! {
                            <ul class="songs">
                                {list.into_iter().map(|s| {
                                    let href = format!("/latihan/{}", s.id);
                                    let keys = s.keys;
                                    view! {
                                        <li>
                                            <A href=href attr:class="song">
                                                <div>
                                                    <div class="title">{s.title}</div>
                                                    <div class="meta">{move || bilah_label(lang.get(), keys)}</div>
                                                </div>
                                                {s.has_audio.then(|| view! {
                                                    <span class="tag">{move || lang.get().t(Str::HasBackingTag)}</span>
                                                })}
                                            </A>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any(),
                        Err(e) => error_view(e, attempt).into_any(),
                    })
                }}
            </Suspense>
            <footer class="home-foot">
                <A href="/studio" attr:class="studio-link">{move || lang.get().t(Str::StudioLaptopLink)}</A>
            </footer>
        </main>
    }
}
