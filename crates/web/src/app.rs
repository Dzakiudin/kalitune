//! Kerangka aplikasi: rute `/` (daftar lagu) dan `/latihan/:id`.

use leptos::prelude::*;
use leptos_router::components::{A, Route, Router, Routes};
use leptos_router::hooks::use_params_map;
use leptos_router::path;

use crate::{
    api,
    errors::{ApiError, user_message},
    fmt::bilah_label,
};

/// Pesan galat + tombol "Coba lagi".
fn error_view(e: &ApiError, retry: RwSignal<u32>) -> impl IntoView + use<> {
    let msg = user_message(e);
    view! {
        <div class="state">
            <p>{msg}</p>
            <button class="btn" on:click=move |_| retry.update(|n| *n += 1)>"Coba lagi"</button>
        </div>
    }
}

#[component]
pub fn App() -> impl IntoView {
    view! {
        <Router>
            <Routes fallback=|| view! { <NotFound/> }>
                <Route path=path!("/") view=SongList/>
                <Route path=path!("/latihan/:id") view=PracticePlaceholder/>
            </Routes>
        </Router>
    }
}

#[component]
fn NotFound() -> impl IntoView {
    view! {
        <header class="bar"><h1>"KaliTune"</h1></header>
        <main class="wrap state">
            <p>"Halaman tidak ditemukan."</p>
            <A href="/" attr:class="btn">"Kembali"</A>
        </main>
    }
}

#[component]
fn SongList() -> impl IntoView {
    let attempt = RwSignal::new(0u32);
    let songs = LocalResource::new(move || {
        attempt.get();
        api::list_songs()
    });

    view! {
        <header class="bar"><h1>"KaliTune"</h1></header>
        <main class="wrap">
            <Suspense fallback=|| view! { <div class="state">"Memuat lagu…"</div> }>
                {move || {
                    songs.get().map(|res| match res {
                        Ok(list) if list.is_empty() => view! {
                            <div class="state"><p>"Belum ada lagu."</p></div>
                        }.into_any(),
                        Ok(list) => view! {
                            <ul class="songs">
                                {list.into_iter().map(|s| {
                                    let href = format!("/latihan/{}", s.id);
                                    view! {
                                        <li>
                                            <A href=href attr:class="song">
                                                <div>
                                                    <div class="title">{s.title}</div>
                                                    <div class="meta">{bilah_label(s.keys)}</div>
                                                </div>
                                                {s.has_audio.then(|| view! { <span class="tag">"ada iringan"</span> })}
                                            </A>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any(),
                        Err(e) => error_view(&e, attempt).into_any(),
                    })
                }}
            </Suspense>
        </main>
    }
}

/// Sementara; diganti halaman latihan di Task 9.
#[component]
fn PracticePlaceholder() -> impl IntoView {
    let params = use_params_map();
    let attempt = RwSignal::new(0u32);
    let song = LocalResource::new(move || {
        attempt.get();
        let id = params.read().get("id").unwrap_or_default();
        async move { api::get_song(&id).await }
    });

    view! {
        <header class="bar"><h1>"KaliTune"</h1></header>
        <main class="wrap state">
            <Suspense fallback=|| view! { <p>"Memuat lagu…"</p> }>
                {move || {
                    song.get().map(|res| match res {
                        Ok(s) => view! { <p>{s.title}</p> }.into_any(),
                        Err(e) => error_view(&e, attempt).into_any(),
                    })
                }}
            </Suspense>
            <A href="/" attr:class="btn">"Kembali"</A>
        </main>
    }
}
