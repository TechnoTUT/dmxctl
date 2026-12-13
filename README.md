# dmxctl

MIDI パッドやパソコンのキーボードで、DMX 照明機材を操作するコントローラーです。Rust と egui で開発しています。Windows・Mac・Linux に対応し、1つの実行ファイルで動作します。

## 主な機能

照明オペレーターを配置できない現場や、照明専用の PC を用意できない現場で、少ない手間で照明を操作するためのアプリです。

- 映像ソフトとの併用\
  TouchDesigner のような高負荷の映像ソフトと同一の PC で動作するよう、常駐中の CPU・メモリ使用量を抑えています。DMX の出力は画面と別のスレッドで処理し、40Hz を維持します
- パッド1つで演出\
  AKAI APC mini mk2 は接続すると自動で認識されます。MIDI コントローラーが無くても、パソコンのキーボードのみで操作できます。色・動き・LED バーの模様・ストロボなどを、機材の種類によらず同一の操作で出力します。他の MIDI 機器や OSC も割り当て可能です
- 無人での動作\
  DJ 機器の CDJ や XDJ から Beat Link Trigger 経由でテンポ・波形の色と大きさ・曲の構成を受信し、自動で照明を制御します。この機能をオートと呼びます。モニターの無い Linux に設置すると、電源の投入のみで常駐します。曲の停止時は待機の色に切り替わり、人が操作すると手動を優先します
- 曲や映像との拍の同期\
  TAP・Ableton Link・MIDI クロック・音声からの自動検出に対応します。エフェクトやチェイスは拍に合わせて動作します
- レーザーの安全設計\
  起動のたびに SAFE 状態になります。ARM したうえで、押下中・常時出力・オートのフレーズのいずれかの合図がある間のみ出力します。禁止した値や動作を許可した範囲は、どの操作から来た値でも出力の直前に必ず補正します。終了時や異常終了時は、安全な値を送信してから停止します
- 出力\
  FT232系の USB-DMX と Art-Net・sACN (E1.31) に対応し、複数の出力を同時に利用できます
- 遠隔操作\
  スマホのブラウザから操作パネルを開けます。別の PC の画面と MIDI コントローラーから、照明を出力している PC を操作することもできます

## Quick start

1. [Releases](https://github.com/TechnoTUT/dmxctl/releases/latest) から、利用する PC に対応したファイルをダウンロードして起動します。ビルドは不要です

   | PC | ファイル | 起動方法 |
   |---|---|---|
   | Windows 10 / 11 | `dmxctl-windows-x86_64.exe` | ダブルクリック |
   | Mac | `DMX-Controller-mac.zip` | 展開して `DMX Controller.app` を開く。初回は右クリック →「開く」 |
   | Linux | `dmxctl-linux-x86_64` / `dmxctl-linux-arm64` | `chmod +x` で実行権限を付与して起動 |

2. 「出力」タブで、USB-DMX か Art-Net・sACN の出力先を追加します
3. 「パッチ」タブで、機材のアドレスを実機の設定と一致させます
4. 「MIDI」タブの「配置」メニューから「おすすめ配置」を選択します。APC mini mk2 とキーボードの割り当てが、現在の機材に合わせて一括で作成されます
5. パッドかキーボードで操作します。キーの割り当ては「キーボード」タブに表示されます

設定は自動で保存されます。ムービング・レーザーの準備や OS 別の注意点は、[導入と最初の準備](docs/getting-started.md) にあります。

## ドキュメント

| 文書 | 内容 |
|---|---|
| [導入と最初の準備](docs/getting-started.md) | ダウンロード、初期設定、バックアップ、別の PC への移行 |
| [本番での操作](docs/operation.md) | APC mini mk2・キーボードの配置、ムービングの動き、レーザー |
| [機能の詳細](docs/features.md) | マップ、パッドの LED・ページ、機材定義、BPM・チェイス、色、LED バー、3D プレビューなど |
| [映像ソフト・DJ 機器との連携](docs/integration.md) | Ableton Link、MIDI クロック、OSC、Beat Link Trigger |
| [オートと常駐](docs/auto.md) | 曲の情報による自動制御、モニターの無い Linux での常駐 |
| [スマホ・別の PC からの操作](docs/remote.md) | 操作パネル、サーバーとクライアント |
| [Mac・Linux での利用](docs/platforms.md) | OS 別の注意点、NDI、デスクトップ環境の無い Linux、USB-DMX |
| [CLI](docs/cli.md) | 起動中のアプリの操作と DMX の値の検証。AI や自動テスト向け |
| [MCP](docs/mcp.md) | Claude Code などの AI のクライアントからの、起動中のアプリの操作 |
| [コンテナでの実行](docs/container.md) | コンテナと Kubernetes での `dmxctl serve` の実行 |
| [開発ガイド](docs/development.md) | ソースからのビルド、テスト、コードの構成 |
| [今後の予定](docs/roadmap.md) | 機能の候補、3D プレビュー、Model Context Protocol (MCP) |

## 開発

```
git clone --recursive https://github.com/TechnoTUT/dmxctl
cd dmxctl
cargo run --release
```

ビルドには Rust が必要です。ブラウザの操作パネルのビルドには、Node.js の 20.19 以降の 20 系か、22.12 以降が必要です。そのほかに必要なものは [開発ガイド](docs/development.md) に、開発の規約は [AGENTS.md](AGENTS.md) にあります。

## ライセンス

Ableton Link は GPLv2 以降のライセンスのため、このアプリには含めていません。Link を利用するときは、別のプログラムの [Carabiner](https://github.com/Deep-Symmetry/carabiner) に TCP で接続します。詳細は [開発ガイド](docs/development.md#ライセンス) にあります。
