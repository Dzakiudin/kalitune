//! Kerangka aplikasi: rute `/` (daftar lagu) dan `/latihan/:id`.

use leptos::prelude::*;
use leptos_router::components::{A, Route, Router, Routes};
use leptos_router::hooks::use_params_map;
use leptos_router::path;

use crate::{api, fmt::bilah_label};

const ERR_CONNECT: &str =
    "Tidak bisa terhubung ke laptop. Pastikan kalitune jalan dan HP di Wi-Fi yang sama.";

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
                        Ok(list) => view! {
                            <ul class="songs">
                                {list.into_iter().map(|s| {
                                    let href = format!("/latihan/{}", s.id);
                                    view! {
                                        <li>
                                            <A href=href attr:class="song">
                                                <span>
                                                    <div class="title">{s.title}</div>
                                                    <div class="meta">{bilah_label(s.keys)}</div>
                                                </span>
                                                {s.has_audio.then(|| view! { <span class="tag">"ada iringan"</span> })}
                                            </A>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any(),
                        Err(_) => view! {
                            <div class="state">
                                <p>{ERR_CONNECT}</p>
                                <button class="btn" on:click=move |_| attempt.update(|n| *n += 1)>
                                    "Coba lagi"
                                </button>
                            </div>
                        }.into_any(),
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
    let song = LocalResource::new(move || {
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
                        Err(_) => view! { <p>{ERR_CONNECT}</p> }.into_any(),
                    })
                }}
            </Suspense>
            <A href="/" attr:class="btn">"Kembali"</A>
        </main>
    }
}
