# 開発ガイド

ソースからビルドする手順、テスト、コードの構成をまとめます。開発の規約と文章の書き方は [AGENTS.md](../AGENTS.md) にあります。

## ソースの取得

```
git clone --recursive https://github.com/TechnoTUT/dmxctl
```

NDI 機能はサブモジュール `moip-engine/` 内の `ndi` クレートを、3D プレビューはサブモジュール `dmxsim/` の画面を利用するため、`--recursive` が必要です。付与し忘れた場合は、`git submodule update --init` を実行します。`scripts/build-*.sh` は、サブモジュールが無ければ自動で取得します。

一度取得すればオフラインでもビルドでき、ネットワークに接続していない PC へフォルダごとコピーして利用できます。crates.io のクレートは `~/.cargo` のキャッシュを参照するため、2GB 以上ある `target/` と `dist/` のコピーは不要です。

## ビルドに必要なもの

### Windows

1. Rust\
   https://rustup.rs の `rustup-init.exe` を既定の設定で導入します。MSVC 版になります
2. Visual Studio Build Tools 2022 の「C++ によるデスクトップ開発」\
   Rust の MSVC 版がリンクに利用します
3. Node.js\
   20.19 以降の 20 系か、22.12 以降が必要です。https://nodejs.org から導入します。npm も同時に導入されます。ブラウザの操作パネルのビルドに利用します
4. FTDI ドライバ\
   FT232R の USB-DMX を接続すると、通常は Windows Update で導入されます。COM ポート方式と D2XX 方式の両方を利用できます
5. NDI Tools\
   NDI を利用する場合のみ必要です。https://ndi.video/tools/ から導入します

### Mac

1. Rust\
   `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
2. Xcode のコマンドラインツール\
   `xcode-select --install`
3. Node.js\
   20.19 以降の 20 系か、22.12 以降が必要です。`brew install node` で導入します。ブラウザの操作パネルのビルドに利用します
4. NDI Tools\
   NDI を利用する場合のみ必要です
5. MinGW-w64\
   Mac から Windows 版も作成する場合のみ必要です。`brew install mingw-w64`

### Linux

1. Rust\
   `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
2. ビルド用のパッケージ
   - Ubuntu / Debian: `sudo apt install build-essential pkg-config cmake libasound2-dev libudev-dev libdrm-dev libgbm-dev libegl-dev libgles-dev libxext-dev`
   - Fedora: `sudo dnf install gcc-c++ pkgconf cmake alsa-lib-devel systemd-devel libatomic libdrm-devel mesa-libgbm-devel mesa-libEGL-devel mesa-libGLES-devel libXext-devel`
   - Arch: `sudo pacman -S base-devel cmake alsa-lib libdrm mesa libxext`
3. Node.js\
   20.19 以降の 20 系か、22.12 以降が必要です。`sudo apt install nodejs npm` で導入されるバージョンがこの範囲に入らない場合は、https://nodejs.org から導入します。ブラウザの操作パネルのビルドに利用します
4. 日本語フォント\
   `sudo apt install fonts-noto-cjk`
5. 権限\
   `sudo usermod -aG dialout,video,input $USER`。USB-DMX と、KMS/DRM の画面・キーボード・マウスに必要です
6. NDI SDK for Linux のライブラリ\
   NDI を利用する場合のみ必要です。導入方法は [Linux での NDI の利用](platforms.md#linux-での-ndi-の利用)
7. MinGW-w64\
   Linux から Windows 版も作成する場合のみ必要です。`sudo apt install mingw-w64`

## ビルド

```
cargo run --release                    # 開発中の確認
bash ./scripts/build-mac.sh            # Mac の上で dist/mac/DMX Controller.app を作る。ユニバーサル版
bash ./scripts/build-windows-mingw.sh  # Mac・Linux から dist/windows/dmxctl.exe を作る
bash ./scripts/build-linux.sh          # Linux の上で dist/linux/dmxctl を作る
cargo build --release -p dmxctl-server # 画面を持たない dmxctl-server のみを作る。cmake や画面用のライブラリは不要
```

- ブラウザの操作パネルは `web/` の React です。`crates/backend/build.rs` が Cargo のビルド中に `npm ci` と `npm run build` を実行し、1つの HTML にして実行ファイルへ埋め込みます。ビルド済みのファイルはコミットしません。`web/node_modules/` が無いとき、または `web/package-lock.json` より古いときに `npm ci` を実行するため、初回と依存の更新後はネットワークへの接続が必要です
- 3D プレビューは、サブモジュール `dmxsim/` の `public/`・`config/`・図面と、three.js のうち dmxsim が読み込むファイルを、`crates/backend/build.rs` が実行ファイルへ埋め込みます。three.js は `dmxsim/` で `npm ci --omit=dev` を実行して取得します。`dmxsim/node_modules/` が無いとき、または `dmxsim/package-lock.json` より古いときに実行します
- Node.js と npm が無くても、`cargo build` と `cargo test` は通ります。警告を出力し、操作パネルと 3D プレビューは「未ビルド」と通知するページになります。サブモジュール `dmxsim/` が未取得のときも同様です。`DMXCTL_CHECK_ONLY=1` のときは npm を呼び出しません。配布物にこのページが入らないよう、`scripts/build-*.sh`・CI・Containerfile は `DMXCTL_REQUIRE_WEB=1` を指定し、npm が無ければエラーにします
- Windows の上では `cargo build --release` で `target\release\dmxctl.exe` が作成されます。追加の DLL は不要で、exe 1つで動作します
- Linux 版は SDL2 を静的リンクしているため、1つの実行ファイルで、デスクトップ環境の有る画面と無い画面の両方に対応します
- `cargo check --target …` で、他の OS 向けの型チェックのみを実行できます

### CI と Release

`.github/workflows/build.yml` で次の処理を実行します。

| 契機 | 処理 |
|---|---|
| push | テスト |
| PR | テストと、Windows 用・Linux 用のビルドの確認 |
| `v0.2.0` のような `v` で始まるタグ | Mac 用・Windows 用・Linux 用をビルドし、GitHub の Release に添付する。Windows と Linux は実行ファイルそのまま、Mac は .app の zip |

Mac が手元に無くても、タグを push すれば Mac 用が作成されます。

## 操作パネルの画面の開発

ブラウザの操作パネルは `web/` にあります。React 19、TypeScript、Tailwind CSS 4、Vite を利用します。

```
cd web
npm ci                  # 初回のみ
npm run dev             # 開発サーバー。http://localhost:5173/
npm run typecheck       # 型の検査
npm run build           # 単一の HTML を web/dist/ に出力する
```

開発サーバーは `/api` を `dmxctl serve` へ中継します。操作パネルを有効にした設定で別のポートに起動し、`DMXCTL_WEB_TARGET` で指定します。本番に触れないよう、`DMXCTL_CONFIG_DIR` と `DMXCTL_NO_MIDI=1` を付与します。

```
DMXCTL_CONFIG_DIR=/tmp/dmxctl-dev DMXCTL_NO_MIDI=1 dmxctl serve --project 設定.json --inputs configured --listen 127.0.0.1:9291
DMXCTL_WEB_TARGET=http://127.0.0.1:8081 npm run dev
```

`設定.json` は、`web_enabled` を true、`web_port` を 8081 にしたプロジェクトです。API の応答の型は `web/src/api.ts` にあり、`crates/backend/src/web.rs` の `state` と `command` に一致させます。片方を変更したら、もう片方も同じ変更で修正します。

## テスト

```
cargo test --release
```

チャンネル定義の欠落・重複、16bit 値、ARM・ブラックアウト、レーザーの禁止値・動いてよい範囲、MIDI・キーボードの割り当て、ムービングの動き、シーンのフェード、エフェクト、Art-Net パケットなどを検証します。Linux では KMS/DRM のキーの変換と拡大率も検証します。

画面を見ずに動作を確認するには、CLI で起動中のアプリや仮想時間のシミュレーションを操作し、最終 DMX 値を検証します。利用方法は [CLI](cli.md) に、例は [examples/cli/](../examples/cli/scenario.json) にあります。

### 実機の確認用テスト

`--ignored` を付与したときのみ動作するテストです。

```
DMXCTL_TEST_PORT=/dev/cu.usbserial-XXXX cargo test --release hw_serial -- --ignored --nocapture    # USB-DMX に3秒送信する
DMXCTL_D2XX_LIB=/usr/local/lib/libftd2xx.dylib cargo test --release hw_d2xx -- --ignored --nocapture
DMXCTL_TEST_PORT=… cargo test --release hw_spot_sweep -- --ignored --nocapture        # ムービングの 9ch / 11ch / 内蔵 のモードを確認する
DMXCTL_TEST_PORT=… DMXCTL_FX=円運動 cargo test --release real_moves_demo -- --ignored --nocapture  # 保存した設定の動きを実機に流す
DMXCTL_NDI_SOURCE=ソース名の一部 cargo test --release hw_ndi -- --ignored --nocapture
DMXCTL_SHEET_DIR=保存先 cargo test --release preset_sheet -- --ignored               # LEDバーの模様の一覧画像を作成する
cargo test --release perf -- --ignored --nocapture                                   # ベンチマーク
```

## 開発用の環境変数・コマンド

| 名前 | 用途 |
|---|---|
| `DMXCTL_CONFIG_DIR=フォルダ` | 本番の設定に触れずに、別の設定で起動する |
| `DMXCTL_WEB_TARGET=http://127.0.0.1:8081` | `web/` で `npm run dev` を実行したときに、`/api` の中継先とするサーバー。指定が無ければ `http://127.0.0.1:8080`。中継先では、操作パネルを有効にした `dmxctl serve` を事前に起動する |
| `DMXCTL_REQUIRE_WEB=1` | ビルド時に、npm が無いことをエラーにする。指定が無ければ、操作パネルを未ビルドのページにしてビルドを継続する。配布物のビルドで利用する |
| `DMXCTL_NO_MIDI=1` | MIDI 機器に自動で接続しない。本番と同時に2つ起動するときに利用する |
| `DMXCTL_SHOT=保存先.png` + `DMXCTL_TAB=タブ名` / `DMXCTL_PAGE=2` / `DMXCTL_SIZE=1280x800` / `DMXCTL_UNIVERSE=2` | 画面を撮影・保存して終了する。見た目の確認用で、KMS/DRM でも利用できる。`DMXCTL_SHOT_FRAMES=150` で、撮影までのフレーム数を延長できる。操作の後に撮影するときに利用する |
| `DMXCTL_KEY_COLOR=1` | 「キーボード」タブを色の段で開く |
| `DMXCTL_PERF=1` | 画面下に、1秒あたりの描画回数と1回あたりの時間を表示する |
| `DMXCTL_KMSDRM=1` / `=0` / `dmxctl kmsdrm` | Linux で、KMS/DRM で必ず起動する / 利用しない。指定が無ければ、`DISPLAY` と `WAYLAND_DISPLAY` が無いときに利用する |
| `DMXCTL_SCALE=1.5` | KMS/DRM の画面の拡大率。指定が無ければ、画面の大きさから自動で決定する |
| `dmxctl headless` | 画面を表示せずに動作させる。`Host::run_headless` で、OSC 受信・Link・オートを必ず ON にする |
| `DMXCTL_D2XX_LIB` / `DMXCTL_NDI_LIB` | ライブラリの場所を直接指定する |
| `DMXCTL_NDI_DIR` / `NDI_ACCEPT_LICENSE=yes` / `NDI_SDK_URL` | コンテナの `dmxctl-fetch-ndi` が利用する。順に、NDI のライブラリの配置先 `/data/ndi` / 使用許諾への同意 / ダウンロード元 |
| `DMXCTL_CARABINER_PORT=17000` | Ableton Link との通信を担う Carabiner に接続するポート。指定が無ければ 17000 |
| `DMXCTL_CARABINER_HOST=ホスト名` | 別の PC や別の Pod で動作している Carabiner に接続する。指定が無ければ同一の PC の Carabiner に接続し、導入済みなら起動する。指定したときは起動しない。ポートは `DMXCTL_CARABINER_PORT` |
| `dmxctl apply-layout` | 保存済みの設定を、おすすめの MIDI 配置にする。事前にバックアップを残す |
| `--remote-listen ADDR` / `dmxctl connect HOST[:PORT]` | サーバーとしてクライアントからの接続を待ち受ける。アドレスは必須で、ポートの既定は 9300 / サーバーに接続するクライアントとして起動する。同一の PC で試すなら `dmxctl serve --project examples/cli/project.json --remote-listen 127.0.0.1:9300` と `DMXCTL_NO_MIDI=1 dmxctl connect 127.0.0.1` |
| `--remote-allow-safety-edit` | サーバーで、クライアントから安全の設定を変更することを許可する。対象は、機材定義の安全な値・ARM の要否と、動いてよい範囲・保護された機材のパッチ・向きの校正・ARM とレーザーの合図の割り当て。既定では、自動操作用の接続と同様に変更できない。確認は `safety_unchanged` で行う |

起動オプションの一覧は `dmxctl help` で表示されます。`--headless`・`--apply-layout`・`--kmsdrm`・`DMXCTL_HEADLESS=1` という以前の書き方も利用できます。

## コードの地図

ソースは5つのクレートに分けています。参照してよい向きは `ui` → `backend` → `core` → `io` → `model` のみです。逆向きの参照はコンパイルが通らず、`tests/layers.rs` が、`model` に機器のクレートが、`core` に画面のクレートが混入していないかを検査します。層ごとに個別に保守できるため、画面の修正時に出力の処理を、機器の対応の追加時に画面の処理を読む必要はありません。

| 層 | 役割 |
|---|---|
| `crates/model/` | 保存する設定・機材定義・色・動き・キーの表。機器にも画面にも依存しないデータと規則 |
| `crates/io/` | エンジンの状態に依存しない、機器とプロトコルの部分。USB-DMX・Art-Net の送出、OSC・MIDI・NDI・音声の入出力、Carabiner への接続。`core` の `io` は、これらを `Core` に接続する橋渡し |
| `crates/core/` | 設定の形、値の合成、機器とプロトコルの入出力。NDI・OSC・USB-DMX・Art-Net・MIDI・音声・Link はここ |
| `crates/backend/` | 画面なしで動作する部分。起動と保存、遠隔操作、ブラウザの操作パネル、自動操作用の CLI |
| `crates/ui/` | 画面。eframe と KMS/DRM、タブごとの描画、見た目 |
| `crates/server/` | 画面を持たない実行ファイル `dmxctl-server`。`core` と `backend` のみに依存し、画面のクレートを含まない。コンテナはこれを利用する |

### core

| ファイル | 内容 |
|---|---|
| `crates/core/src/engine.rs` | 共有状態の `Core`。合成と出力の部品は `engine/` の `runtime.rs`・`render.rs`・`guard.rs`・`safety.rs`・`output_loop.rs`・`glide.rs` に分割している。順に、実行中の状態 / ユニバースごとのフレームの合成 / 出力の直前の値の補正 / 異常時の安全なフレーム / 40Hz の出力スレッド / OSC で受けた値の追従 |
| `crates/core/src/engine/` | `Core` の操作を分野ごとに分割したもの。`binding.rs` は MIDI の受信と割り当ての実行、`tempo.rs` は BPM・Link・MIDI クロック・音声・チェイス、`palette.rs` は色とメイン/サブ色、`scene.rs` はシーン・位置・フェード、`pair.rs` はペア |
| `crates/core/src/engine/auto.rs` | オート。OSC で曲の色・明るさ・フレーズが届いているかを確認し、届かないときは待機の見た目を、出力の直前、フラッシュの後に重ねる。フレーズのプリセットの見た目を適用する `apply_look` と、BLT の様子を返す `blt_state` もここにある |
| `crates/model/src/motion.rs` / `crates/core/src/engine/motion.rs` | ムービングの動きを、形×1周の長さ×揃え方×向きから傾きとして計算する / その結果を、`render` の中のエフェクトの後でパン/チルトに書き込む |
| `crates/core/src/live.rs` | 画面・MIDI から実行中の状態を変更する操作 `LiveOp`。必ず `Core::live` を通す。クライアントでは、トレイト `LiveForward` を通してサーバーへ送信する |
| `crates/model/src/project.rs` | 保存する設定 `project.json` と、割り当ての種類 `Action` |
| `crates/model/src/fixture.rs` | 機材定義。内蔵のものはリポジトリの `fixtures/` から取り込む |
| `crates/model/src/keys.rs` | キーボードの割り当て `TriggerKind::Key`。番号は 段×16+位置 |
| `crates/model/src/color.rs` / `crates/core/src/look.rs` / `crates/model/src/pixel.rs` | 色 / フレーズの見た目 / LED バーの模様のプリセット4セット |
| `crates/core/src/led.rs` / `crates/model/src/layout.rs` | パッド LEDの計算 / APC mini mk2 のおすすめの MIDI 配置 |
| `crates/core/src/observe.rs` | 実行の観測 `Observe`。`Runtime` の `observe` が保持する。記録の入口と診断をまとめ、観測の有無を他の実行中の値と混在させない |
| `crates/core/src/recorder.rs` / `crates/core/src/trace.rs` / `crates/core/src/hold.rs` | 実行の記録の入口 / 指定した機材の合成の段階の記録 / 遠隔操作で押している間の記録。`Core` が保持するため、ここに配置する。ファイルへの書き込みや問い合わせは `backend` 側にある |
| `crates/io/src/opendmx.rs` / `crates/io/src/output.rs` | USB-DMX / Art-Net・sACN (E1.31) の出力。sACN の送信元の識別子である CID は起動ごとに生成し、停止時は終了の合図を3回送信する |
| `crates/io/src/ndi.rs` / `crates/core/src/io/ndi.rs` | NDI の受信で、映像の平均色と音の色を取得する。読み込みと呼び出しは、`crates/io/Cargo.toml` の `moip-ndi` にある moip-engine の `ndi` クレートで行う。更新するときは、`git -C moip-engine checkout <コミット>` の後に `git add moip-engine` を実行する |
| `crates/core/src/io/osc.rs` | OSC の受信と、アドレスごとの操作 |
| `crates/io/src/midi.rs` / `crates/core/src/io/midi.rs` / `crates/model/src/apcmini.rs` | MIDI のポートの一覧・入出力とバイト列の解釈 / 受信した入力で `Core` を動作させる接続の管理 / APC mini mk2 のパッド・ボタン・フェーダーの番号。AKAI の Communications Protocol v1.0 に準拠する |
| `crates/io/src/audio.rs` / `crates/core/src/io/audio.rs` | 音声の入力とテンポの検出 / 検出の結果を `Core` に渡す橋渡し |
| `crates/io/src/link.rs` / `crates/io/src/carabiner.rs` | Ableton Link / Link の窓口の Carabiner への接続とダウンロード |

### backend

| ファイル | 内容 |
|---|---|
| `crates/backend/src/host.rs` | 画面によらずに動作する部分の `Host`。Core・出力ループ・MIDI/OSC/Link/NDI/音声/操作パネル・自動操作用の接続・保存を保持する。画面は `Host` を1つ保持し、headless と serve は `Host` のみで動作する |
| `crates/backend/src/project_patch.rs` | 画面の1フレームで変わったプロジェクトの差分 `Change` を作成・適用する。クライアントの編集をサーバーへ送信するのに利用する |
| `crates/backend/src/remote.rs` | `--remote-listen` のサーバーと `dmxctl connect` のクライアントの通信。`remote/` の `state.rs`・`server.rs`・`client.rs` に分割している。食い違いを防ぐ仕組みは先頭のコメントにある |
| `crates/backend/src/cli.rs` / `crates/backend/src/control.rs` / `crates/backend/src/commands.rs` / `crates/backend/src/editing.rs` / `crates/backend/src/recording.rs` / `crates/backend/src/diagnostics.rs` | 自動操作・検証用の [CLI](cli.md)。順に、サブコマンド / 制御用の接続 / 操作 / 設定の編集と検証 / 記録のファイルへの書き込み / `explain` などの診断 |
| `crates/backend/src/mcp.rs` | [MCP](mcp.md) のサーバー。標準入出力の JSON-RPC を、制御用の接続の操作に変換して中継する。`wait` と `explain` は `diagnostics.rs` の処理を共有する |
| `crates/backend/src/preview.rs` / `dmxsim/` | 3D プレビュー。サブモジュール `dmxsim/` の画面を `127.0.0.1` のみで配信し、dmxsim の `server.mjs` と同じ URL と `/events` の Server-Sent Events で、安全処理後の DMX 値を送る。画面を開いている間のみ `Core` を `try_lock` で借り、出力スレッドを待たせない。dmxsim の配置 `config/patch.json` とパッチの不一致の検出と、ブラウザを独立したウィンドウで開く処理もここにある。dmxsim を上げるときは `git -C dmxsim checkout <コミット>` してから `git add dmxsim` |
| `crates/backend/src/controls.rs` | 制御用の接続やパネルから、割り当てを押したり離したりする操作 |
| `crates/backend/src/web.rs` / `crates/backend/build.rs` / `web/` | ブラウザの操作パネル。画面は `web/` の React と Tailwind で、`build.rs` が単一の HTML にビルドして `include_str!` で埋め込む。サーバーは std の TCP で最小限の HTTP を扱う。`GET /` でページ、`GET /api/state` で様子、`POST /api/cmd` で操作、`GET /api/events` で様子の変化を Server-Sent Events として受信する。`/api/events` は接続を保持し、同時接続は16件までで、超過すると 503 を返す。画面は 503 のときのみ、1秒ごとに `/api/state` を再取得し、30秒ごとにストリームへの復帰を試行する。様子は全接続で共有し、200 ms ごとに1回のみ生成する。オートの残り秒数と盛り上がりは表示の精度に丸め、見た目が変化しない間は送信しない。合言葉は `X-Pin` ヘッダー |

### ui

| ファイル | 内容 |
|---|---|
| `src/main.rs` / `crates/ui/src/app.rs` | 起動 / 画面。起動では最初の引数で動作方法を選択し、eframe か KMS/DRM かを決定する。`App::new`・`App::frame`・`App::shutdown` は eframe に依存しないので、どちらの基盤からも呼び出せる |
| `crates/ui/src/map.rs` | メイン画面の「MIDI」タブ。`crates/ui/src/map/` に、図の描画 `pad.rs` と右のパネル `stage.rs` / `settings.rs` がある |
| `crates/ui/src/remote.rs` | 起動後にサーバーの待ち受けを開始する欄と、「サーバーに接続…」の入力欄。接続を確認してから、`entry::spawn_self` で `connect` として再起動する。待ち受けの設定は保存しない |
| `crates/ui/src/keys.rs` | キーの図を表示する「キーボード」タブ |
| `crates/ui/src/laser.rs` / `crates/ui/src/auto.rs` | 「レーザー」タブ / 「オート」タブ。「オート」タブは、フレーズごとの見た目のプリセット `AutoPreset` / `PhraseLook` の表 |
| `crates/ui/src/` の `binding.rs`・`control.rs`・`midi.rs`・`output.rs`・`pair.rs`・`patch.rs`・`profile.rs`・`sequence.rs`・`show.rs` | 残りのタブ。ファイル名とタブが対応する |
| `crates/ui/src/theme.rs` / `crates/ui/src/shot.rs` | 色・フォントなどの見た目 / 画面を撮影して保存する |
| `crates/ui/src/kmsdrm.rs` / `crates/ui/src/kmsdrm/` | Linux 専用。デスクトップ環境の無い画面に、SDL2 の KMSDRM と OpenGL ES の egui_glow で描画するループ / キーの変換・タッチ |

### その他

| ファイル | 内容 |
|---|---|
| `Containerfile` / `.dockerignore` / `deploy/container/fetch-ndi.sh` / `deploy/kubernetes/` | コンテナのイメージと Kubernetes のマニフェスト。`fetch-ndi.sh` はイメージの中で `dmxctl-fetch-ndi` になり、利用者が NDI のライブラリを公式サイトから取得する。`deploy/kubernetes/components/ndi/` は、それを initContainer で実行する追加分。イメージは `dmxctl-server` をビルドし、画面を利用せず `dmxctl serve` のみを動作させる。手順は [コンテナでの実行](container.md) |

単体テストは、層ごとに `crates/core/src/tests/`・`crates/backend/src/tests/`・`crates/ui/src/tests/` に置きます。複数の層にまたがる検証は、ルートの `tests/` に置きます。ルートのクレートは、起動の `src/main.rs` と、結合テストが利用する再公開のみを保持します。他のクレートのテストが利用する補助は、`dmxctl-core` の機能 `test-support` で公開します。

### 設計の要点

| 項目 | 内容 |
|---|---|
| 機材定義 | 「機材定義」タブで、モード・チャンネル・値の範囲・16bit・安全値・カテゴリを作成・編集する。実体は設定フォルダの `fixtures/*.json` で、直接記述もできる。内蔵の定義はリポジトリの `fixtures/` |
| 対象の指定 | 機材単体 / グループ / 同一機種すべて / すべて。`dimmer` や `color` などの機能名で指定するため、機種が異なっても同一の割り当てが有効 |
| パッドの動作 | 連続のフェーダー / 押下中 / トグル / ワンショット |
| 割り当ての入力 | MIDI のノートと CC は、ページ別に割り当て可能。他に、パソコンのキーボードと OSC アドレス |
| エフェクト | 対象チャンネルを 最小〜最大 で周期的に変化させる。波形はサイン/三角/ノコギリ/矩形/ランダムで、位相と機材ごとのずれを付与できる |
| 出力 | 専用スレッドで40Hz 固定。画面の更新頻度とは無関係 |

## 性能の目安

14論理コアの PC で、機材8台・エフェクト・チェイス・ペアを動作させながら Art-Net を40Hz で送信する、負荷の高い構成で測定しました。

| 項目 | 結果 |
|---|---|
| 1フレームの合成。機材16台・割り当て64件・エフェクト4件・チェイス2件・ペア3件 | 約12µs。40Hz の周期25,000µs の0.05% |
| 80個のパッド LED の計算 / MIDI 1メッセージ | 約30µs / 約0.4µs |
| DMX 出力の間隔 | 平均25.0ms で40回/秒。p99 は26ms 前後 |
| CPU の全コアが飽和しているとき | 出力は40回/秒のまま。間隔の最悪値は+10ms 程度 |
| メモリ | 起動後 約90MB の Private で一定。100秒以上動作させても増加しない |
| 1コア換算の CPU | コントロール/マップ表示 約2〜3% / 前面が他のアプリのとき 約1.4% / 最小化 0% / モニター表示 約11% |
| LED バー 32ピクセル×2本 + ピクセルエフェクト2つを追加した構成 | 1フレームの合成 約36µs。周期の0.14% |
| Link・OSC を有効にしたとき | コントロール表示 約1〜2% / Link の通信で最小化 約1% / OSC を60回/秒受信し続けている間 約5%。出力は40回/秒・p99 26ms のまま |

- DMX の出力は画面とは別のスレッドで動作するため、画面の表示状態や画面の処理の重さは、出力の間隔に影響しません
- 描画は操作時・MIDI 入力時・拍の頭に限定し、1回あたり約10〜15ms の CPU 負荷に抑えています。モニター表示中は10fps、ウィンドウが前面にないときは通常1秒に1回、モニターは4fps です
- 映像などの重いアプリと同居するときは、このウィンドウを最小化するか、他のアプリを前面に出すと、CPU 使用率はほぼゼロになります

## よくある問題

- USB-DMX が開けない、Resource busy と表示される\
  QLC+ など、別の照明ソフトが利用していないかを確認します
- NDI のライブラリの同梱\
  配布条件のため同梱しません。インストール済みの NDI Tools、Linux では NDI SDK のものを読み込みます。探索順は `DMXCTL_NDI_LIB` → macOS の NDI Tools のアプリの中 → `NDI_RUNTIME_DIR_V6`/`V5` → 各 OS の標準の場所 です。後ろの2つは moip-engine の `ndi` クレートが探索します
- FTDI の D2XX ライブラリの同梱\
  配布条件のため同梱しません。利用者が FTDI の配布元から導入したものを、実行時に読み込みます。探索順は `DMXCTL_D2XX_LIB` → 設定フォルダに配置したもの → 各 OS の標準の場所 です。Windows は FTDI ドライバの `ftd2xx.dll` を利用します
- レーザーの安全処理\
  場所は `crates/core/src/engine/guard.rs` の `guard_values` と、`crates/core/src/engine/safety.rs` の `emergency_stop` です。機材定義の `forbid` で禁止したオートショー・サウンド・パン/チルトの自動の動きと、機材ごとの `limits` で決めた動いてよい範囲は、出力の直前に必ず補正します。内蔵の定義を上書きしても、`forbid` は引き継ぎます。異常終了時・終了シグナル・シャットダウン・Mac/Linux で画面を経由せずに `exit()` したときは、レーザー OFF・明るさ0の安全なフレームを約0.3秒送信してから終了します。Windows のシャットダウンは非表示のウィンドウで `WM_ENDSESSION` を受信して検知します。処理は `watch_windows_shutdown` にあります。`exit()` のときは `atexit` を利用します
- KMS/DRM\
  「画面を開けませんでした」と表示されて画面が出ないときは、`video` グループに所属しているか、デスクトップ環境など他のアプリが画面を使用していないかを確認します。キー・マウスが無効なときは、`input` グループへの所属を確認します
- ムービングのチルト\
  128が真上です。動きのプリセットはチルトを大きく振る設計です
- `project.json` の直接編集\
  実行中のアプリは5秒ごとに設定を自動保存するため、`project.json` を直接編集するときは、事前にアプリを終了します

## ライセンス

Ableton Link は GPLv2 以降のライセンスのため、このアプリには含めていません。Link を利用する部分は別のプログラムの [Carabiner](https://github.com/Deep-Symmetry/carabiner) に TCP で接続する構成です。Carabiner は同梱せず、利用者がボタンを押すか `dmxctl carabiner install` を実行したときのみ、配布元から取得します。そのため、このアプリの配布時に Link のソースを公開する必要はありません。

3D プレビューで埋め込む dmxsim と three.js は、どちらも MIT ライセンスです。

Carabiner を一緒に配布する場合は、Carabiner と Link のソースを公開し、GPL に従います。
