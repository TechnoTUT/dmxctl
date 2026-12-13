# Mac・Linux での利用

Windows と同一の機能を Mac・Linux でも利用できます。この文書では OS 別の違いと注意点をまとめます。ソースからビルドする手順は [開発ガイド](development.md) にあります。

## Mac での利用

Release の `DMX-Controller-mac.zip` は Apple Silicon と Intel の両方で動作するユニバーサル版です。

- 設定の保存場所は `~/Library/Application Support/dmxctl/` です。中身は Windows の `%APPDATA%\dmxctl\` と同一のため、`project.json` をコピーすればそのまま利用できます
- 保存のショートカットは ⌘S です。他のキーは Windows と同一です
- FT232系の USB-DMX は Mac 標準のドライバで `/dev/cu.usbserial-…` として認識され、「出力」タブの COM ポートの一覧に表示されます。D2XX を利用する場合は、[FTDI の配布元](https://ftdichip.com/drivers/d2xx-drivers/) から `libftd2xx.dylib` を取得し、`/usr/local/lib/` か設定フォルダに配置します。このアプリには同梱していません
- 簡易署名のアプリのため、ダウンロードしたものを初回に開くと「開発元を確認できません」と表示されます。Finder でアプリを右クリック →「開く」で開けます。macOS 15 以降で開けないときは、「システム設定」→「プライバシーとセキュリティ」の「このまま開く」を押します
- 初めて Art-Net・sACN・OSC を利用するとき、「ローカルネットワーク上のデバイスの検索と接続」の許可を求められます。ここで許可します

## Linux での利用

X11 と Wayland のどちらでも動作します。コンソールのみの PC や Raspberry Pi など、デスクトップ環境の無い Linux でも、画面に直接出力して利用できます。詳細は [デスクトップ環境の無い Linux での利用](#デスクトップ環境の無い-linux-での利用) にあります。

Release の Linux 版 `dmxctl-linux-x86_64` / `dmxctl-linux-arm64` は Debian 12 の環境でビルドしているため、Debian 12・Raspberry Pi OS Bookworm・Ubuntu 24.04 以降で動作します。古い環境では `GLIBC_2.xx not found` で起動できないため、その環境でビルドします。手順は [開発ガイド](development.md#linux) にあります。デスクトップ環境の無い画面で利用する SDL2 は `dmxctl` に内蔵しているため、動作させる PC に追加で導入するものはありません。

### Linux での違い・注意点

- 設定の保存場所は `~/.config/dmxctl/` です。`XDG_CONFIG_HOME` が設定されていればその下になります。中身は Windows・Mac と同一です
- 保存のショートカットは Ctrl+S です
- 日本語フォントは、Noto Sans CJK があればそれを利用し、無ければ fontconfig が選択する日本語フォントを利用します。文字が □ で表示されるときは、`sudo apt install fonts-noto-cjk` などで導入します
- FT232系の USB-DMX は標準のドライバで `/dev/ttyUSB0` などとして認識されます。開けないときは `sudo usermod -aG dialout $USER` を実行した後、再ログインします
- D2XX を利用する場合は、FTDI の `libftd2xx.so` を導入し、`sudo rmmod ftdi_sio` で標準のドライバを無効化します。通常は COM ポート方式で十分です
- MIDI・音声入力は ALSA を利用します。PipeWire や PulseAudio の環境でもそのまま動作します
- メニューに表示したいときは、`dmxctl` を PATH の通った場所に配置し、`scripts/linux/dmxctl.desktop` を `~/.local/share/applications/` にコピーします
- ufw や firewalld でファイアウォールを有効化している場合は、利用する機能の UDP ポートを開放します。OSC 受信は既定で 9000、Ableton Link は 20808 です。Link の通信を担当するのは Carabiner です。dmxctl が Carabiner へ接続する 17000 は同一の PC 内でのみ利用するため、開放は不要です。Art-Net・sACN の送信のみであれば、開放は不要です
- Ctrl+C・`kill`・ログアウト・シャットダウンで終了のシグナルを受信したときも、レーザー OFF・明るさ0の安全な値を送信してから停止します
- NDI の利用には NDI SDK のライブラリが必要です。次の [Linux での NDI の利用](#linux-での-ndi-の利用) を参照します

### Linux での NDI の利用

Linux には NDI Tools が無いため、NDI を利用する場合に限り、NDI SDK for Linux の `libndi.so.6` を導入します。配布条件によりアプリには同梱していませんが、ライブラリが無くても起動します。

```sh
curl -fLO https://downloads.ndi.tv/SDK/NDI_SDK_Linux/Install_NDI_SDK_v6_Linux.tar.gz
tar -xzf Install_NDI_SDK_v6_Linux.tar.gz
sh Install_NDI_SDK_v6_Linux.sh       # 使用許諾を確認して同意する場合は y。現在のフォルダに「NDI SDK for Linux」ができる
sudo cp -P "NDI SDK for Linux/lib/x86_64-linux-gnu/"libndi.so* /usr/local/lib/
sudo ldconfig
```

- 導入の成否は、`/sbin/ldconfig -p | grep libndi` に `libndi.so.6` が表示されるかで確認します。導入済みであれば、dmxctl の2ページ目の設定パネルで NDI のソースを選択できます
- 64bit の Raspberry Pi OS では `x86_64-linux-gnu` の代わりに `aarch64-rpi4-linux-gnueabi` のフォルダのものを利用します
- `sudo` を利用せずに試すときは、`DMXCTL_NDI_LIB="$PWD/NDI SDK for Linux/lib/x86_64-linux-gnu/libndi.so.6" ./dmxctl` のように、配置した場所を直接指定して起動します
- 導入後はダウンロードしたファイルと「NDI SDK for Linux」のフォルダを削除できます

### デスクトップ環境の無い Linux での利用

X11 や Wayland のデスクトップ環境が無い PC では、コンソールの tty から `dmxctl` を起動するのみで、画面全体に直接表示します。SDL2 の KMSDRM を利用し、KMS/DRM で描画します。照明卓専用の小型 PC や Raspberry Pi で、余計なものを導入せずに動作させられます。

#### 準備

1. Release の `dmxctl-linux-x86_64` / `dmxctl-linux-arm64` か、`./scripts/build-linux.sh` で作成したものを利用します。動作させる PC には OpenGL ES に対応した Mesa などの GPU ドライバと、日本語フォント `fonts-noto-cjk` を導入します。GPU ドライバは通常、導入済みです
2. 画面とキーボード・マウスを利用できるよう、ユーザーを `video` と `input` のグループに追加して、再ログインします。`dialout` は USB-DMX 用です

   ```
   sudo usermod -aG video,input,dialout $USER
   ```

   `input` に所属していないと、画面は表示されてもキーボード・マウスが無効です。このときは画面下に通知が表示されます

3. コンソールにログインし、`./dmxctl` で起動します。SSH から起動することもでき、画面はその PC に接続したモニターに表示されます

#### 操作・違い

- 画面全体に表示します。拡大率は画面の大きさから自動で決定し、1920×1080 なら1.25倍です。変更したいときは `DMXCTL_SCALE=1.5 ./dmxctl` のように指定します
- 閉じるボタンが無いため、「ファイル」メニューの「終了」か Ctrl+Q で終了します。起動した端末で Ctrl+C を押しても、安全に停止します
- 「別名で保存」や「開く」のファイル選択画面は表示できないため、「ファイル」メニューには表示しません。設定は従来どおり自動保存され、「バックアップから戻す」は一覧から選択できます
- タッチパネルは触れた箇所をクリックとして扱います。触れたまま動かすとドラッグになります
- トラックパッドは、1本指で移動、タップで左クリック、2本指タップで右クリック、2本指ドラッグでスクロールします。押し込みクリックも利用できます
- 日本語入力は利用できません。名前の欄などには英数字を入力します
- デスクトップ環境など、他のアプリが画面を使用している間は起動できません
- KMS/DRM を利用するかどうかは、通常は自動で決定します。環境変数 `DISPLAY` と `WAYLAND_DISPLAY` が無ければ利用します。`dmxctl kmsdrm` か `DMXCTL_KMSDRM=1` で必ず利用し、`DMXCTL_KMSDRM=0` で利用しません

#### 電源の投入時に自動で起動する例

1. tty1 に自動ログインするよう設定します。次のコマンドで開いた画面に、下の内容を記述して保存します。`ユーザー名` は自分のユーザー名に置換します

   ```
   sudo systemctl edit getty@tty1
   ```

   ```
   [Service]
   ExecStart=
   ExecStart=-/sbin/agetty --autologin ユーザー名 --noclear %I $TERM
   ```

2. `~/.bash_profile` の末尾に、tty1 のときのみ起動するよう記述します。パスは `dmxctl` を配置した場所に合わせます

   ```
   if [ "$(tty)" = /dev/tty1 ]; then ~/dmxctl/dmxctl; fi
   ```

   アプリを終了するとコンソールに戻ります。`~/dmxctl/dmxctl` の前に `exec` を付与すると、終了後も自動で再起動します

## USB-DMX

FT232系の USB-DMX は BREAK→スタートコード→スロットという DMX のフレームを、PC 側で生成して送信し続ける方式です。接続方法は2通りあります。

- COM ポート\
  FTDI ドライバが作成する仮想 COM ポートに、250000bps 8N2 と BREAK で送信します。最初はこちらを試します
- D2XX\
  FTDI のライブラリを実行時に読み込み、直接制御します。ライブラリは、Windows では FTDI ドライバに同梱の `ftd2xx.dll`、Mac では利用者が導入した `libftd2xx.dylib`、Linux では `libftd2xx.so` です。ライブラリが無くても、アプリ自体は起動します

抜き差しや電源断で切断されても、自動で再接続します。
