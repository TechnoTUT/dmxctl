# 映像ソフト・DJ 機器との連携

映像ソフトや DJ 機器とテンポを同期し、OSC で照明を操作する方法です。Ableton Link・MIDI クロック・OSC・Beat Link Trigger を扱います。

## テンポの同期

「BPM/チェイス」タブの「同期」→「テンポの元」で選択します。上部の BPM の横に状態が表示されます。`Link 2` は接続しているアプリの数、`CLK` は MIDI クロックの受信中を示します。

| テンポの元 | 動作 |
|---|---|
| 内部 | 既定。このアプリで TAP や手入力で決定した BPM を利用する |
| Ableton Link | 同一の PC や同一のネットワークにある Link 対応アプリと、テンポと小節の頭が一致する。TouchDesigner の Ableton Link CHOP、Resolume、Ableton Live、DJ ソフトなどが対応している。相手のテンポ変更に追従し、こちらの TAP・BPM 変更・頭出しも相手に伝わる |
| MIDI クロック | 外部から入力される、1拍24回の MIDI クロックでテンポと拍を決定する。Start の 0xFA で小節の頭に合わせる。クロックが途切れても、最後のテンポのまま内部で動作を継続するため、照明は停止しない。入力には、メインの MIDI 入力か、loopMIDI のような仮想ポートなど別のポートを選択できる。クロックの受信中は、BPM の手入力と TAP は無効 |

- Carabiner の必要性\
  Link はライセンスの都合でこのアプリに含めておらず、別のプログラムの [Carabiner](https://github.com/Deep-Symmetry/carabiner/releases) が Link に参加します。このアプリは同一の PC で動作する Carabiner に、ポート 17000 で接続します。ポートを変更したときは、環境変数 `DMXCTL_CARABINER_PORT` に同一の番号を設定します
- 別の PC や Pod の Carabiner\
  環境変数 `DMXCTL_CARABINER_HOST` にホスト名か IP アドレスを設定すると、そのホストの Carabiner に接続します。この場合、このアプリは Carabiner を起動しません。Kubernetes で、Link の VLAN にのみ接続した Pod で Carabiner を動作させるときに利用します。Carabiner は、接続先のポートを `127.0.0.1` 以外でも待ち受けている必要があります
- 導入方法\
  テンポの元を Link にして、「Carabinerをダウンロードして入れる」を押します。画面の無い PC では `dmxctl carabiner install` で導入します。配布元の GitHub から取得し、検証した値と一致したときのみ、設定フォルダの `carabiner/` に配置します。自動では取得しません。Windows・Mac・Linux 用があり、Linux は x86_64 と arm64 に対応します
- 起動\
  導入後は、Link を利用するときにこのアプリが自動で Carabiner を起動し、終了時に停止します。既に他のプログラムが Carabiner を起動していれば、それに接続します。自分で導入した Carabiner を利用する場合は、事前に起動します
- 未接続のとき\
  Carabiner に接続していないときは、「BPM/チェイス」タブに「Carabinerにつながっていません」と表示されます。その間は、内部の時計で拍が進みます。接続が回復すれば、自動で切り替わります
- 再接続時のテンポ\
  再接続したときに Link の他の参加者がいなければ、切断前のテンポに戻します。参加者がいれば、そのセッションのテンポに合わせます
- Beat Link Trigger との併用\
  BLT も Carabiner を利用します。BLT が Carabiner を起動していれば、このアプリはそれにそのまま接続するため、別途起動する必要はありません
- ファイアウォール\
  Windows では、Carabiner や OSC を初めて有効化したときにファイアウォールの確認が表示されます。別の PC と接続する場合は「許可」が必要です。Linux でファイアウォールを有効化している場合は、[Linux での利用](platforms.md#linux-での利用) を参照します
- TouchDesigner\
  Ableton Link CHOP の `Enable` を ON にするのみで、このアプリとテンポ・拍が一致します。Beat CHOP などで作成した映像の動きと、照明の BPM 同期エフェクト・チェイスが同一の拍で動作します

## OSC 受信

「MIDI/OSC」タブの「OSCを受信」を ON にします。UDP で、既定のポートは 9000 です。TouchDesigner なら、OSC Out CHOP か OSC Out DAT から送信します。

- 割り当てへの OSC アドレスの付与\
  マップ・MIDI・OSC タブの割り当ての「OSC」欄にアドレスを記入するか、「OSCラーン」を押してから送信すると登録されます。MIDI と同一の動作を OSC でも実行でき、MIDI と OSC の両方を付与することもできます。値は 0〜1 です。フェーダー系はそのまま利用し、ボタン系は 0.5 以上で押下扱い、値が無ければ1回の押下として扱います。OSC の割り当ては、ページに関係なく反応します
- 固定のアドレス\
  割り当てなしで利用できるアドレスです。一覧は画面の「OSCで使えるアドレス」にも表示されます

| アドレス | 内容 |
|---|---|
| `/dmx/master f` | 全体光量。0〜1 |
| `/dmx/blackout f` | 1 で ON、0 で OFF |
| `/dmx/laser f` / `/dmx/laser/latch f` | ARM 済みのレーザーを出力する。`/dmx/laser` は 1 を送信し続けている間のみ出力し、1秒途絶えると停止し、0 で即座に停止する。送信側が停止しても出力が残らないようにするため / `/dmx/laser/latch` は常時出力の ON/OFF |
| `/dmx/bpm f` / `/dmx/tap` / `/dmx/resync` | BPM の数値 / タップ / 頭出し |
| `/dmx/scene s` / `/dmx/position s` | シーン / 位置プリセットを名前で呼び出す |
| `/dmx/color s` / `/dmx/hue f` | 色を `赤` や `red` などの名前で / 色相を 0〜1 で一周。全体/個別スイッチに従う |
| `/dmx/main s` / `/dmx/sub s` | メイン色 / サブ色。色相は `/dmx/main/hue f`・`/dmx/sub/hue f` |
| `/dmx/swap` / `/dmx/swap/auto f` | メイン⇄サブ入れ替え / 拍で自動入れ替えを 1 か 0 で |
| `/dmx/main/rgb f f f [秒]` / `/dmx/sub/rgb f f f [秒]` | メイン色 / サブ色を RGB で。値は 0〜1 で、0〜255 も可。受信した色へ滑らかに近づく。4つ目の数値で、近づく速さを秒で指定する |
| `/dmx/main/rgb/at f f f 秒` / `/dmx/sub/rgb/at …` | 先読みした色。その秒数後にちょうどその色になるよう、直線的に近づく。遅延の補正に利用する。下の Beat Link Trigger の例を参照 |
| `/dmx/rgb/smooth f` / `/dmx/rgb/off` | RGB で受信した色へ近づく標準の速さを秒で。0 なら即座に変化する。画面でも変更可能 / RGB の色を停止してパレットの色に戻す |
| `/dmx/level f [秒]` / `/dmx/level/at f 秒` | 波形の大きさなどの明るさ。0〜1 で、全体光量に乗算する。色と同様に、滑らかに、または先読みで近づく |
| `/dmx/level/depth f` / `/dmx/level/off` | 明るさの効き具合。0 なら無効、1 なら明るさ0 のとき真っ暗。標準は 0.7 で、画面でも変更可能 / 停止 |
| `/dmx/phrase s` | 曲のフレーズ。`intro` / `verse` / `chorus` / `bridge` / `up` / `down` / `outro`。下の [Beat Link Trigger との連携](#beat-link-trigger-との連携) を参照 |
| `/dmx/effect s f` / `/dmx/chase s f` | エフェクト / チェイスの ON/OFF。名前と 1 か 0 を送信する |
| `/dmx/page i` | パッドのページ。1〜8 |
| `/dmx/fixture/<ID>/<機能> f` | 機材1台のチャンネル。0〜1。例: `/dmx/fixture/1/dimmer` |
| `/dmx/all/<機能> f` | 全機材のチャンネル。0〜1。例: `/dmx/all/pan` |

- `#bundle` のバンドルにも対応しています。OSC を連続で受信していても、画面の更新は0.25秒に1回までに抑制します
- RGB で受信した色は保存しません。パッドや画面で手動で色を選択すると、RGB の受信は停止した扱いになり、手動で選択した色が有効になります。NDI の色を利用している系統では、NDI の色が優先です

## Beat Link Trigger との連携

Beat Link Trigger (BLT) を利用すると、CDJ や XDJ などの DJ 機器から、テンポ・波形の色・曲の構成を受信して照明に利用できます。曲の構成とは、イントロやサビなどのフレーズのことです。BLT は [GitHub](https://github.com/Deep-Symmetry/beat-link-trigger) から入手できます。

- テンポ\
  BLT の Ableton Link の機能で、マスタープレイヤーのテンポと拍を Link に送出します。このアプリではテンポの元を「Ableton Link」にします。詳細は [テンポの同期](#テンポの同期)
- 波形の色からメイン色へ\
  BLT から、少し先の位置の波形の色を `/dmx/main/rgb/at r g b 秒` で送信します。このアプリは、その秒数後にちょうどその色になるよう、直線的に色を変化させます。BLT の受信間隔やネットワーク・照明の遅延を先読みで補正するため、曲と色がずれません。次の色が届くと現在値から連続し、途切れずに滑らかに変化します。先読みしない `/dmx/main/rgb` でも利用できます。受信した色へ滑らかに近づきますが、その分わずかに遅延します
- 波形の大きさから明るさへ\
  同様に `/dmx/level/at 大きさ 秒` で送信すると、曲の大きい箇所で明るく、静かな箇所で暗くなります。全体光量に乗算します。どこまで暗くするかは「MIDI/OSC」タブの「効き具合」で決定します。標準は70%で、100%なら無音のとき真っ暗です
- フレーズによる照明の切り替え\
  BLT から `/dmx/phrase` にフレーズの名前を送信します。次のどちらかが動作します
  1. `/dmx/phrase/<名前>` を OSC アドレスに付与した割り当て。たとえば `/dmx/phrase/chorus` を、ストロボのパッドの動作に付与します。「OSCラーン」を押し、BLT から1回送信して登録することもできます
  2. 割り当てが無ければ、オートのプリセットの見た目と、同一の名前のシーンが動作します。オートについては [オート](auto.md#オート) を参照します。名前は英語の `chorus` でも、日本語の `サビ`・`イントロ`・`バース`・`ブリッジ`・`アップ`・`ダウン`・`アウトロ` でも有効です。`verse2` のような番号付きは `verse` や `バース` として扱います
- 受信状態の表示\
  「MIDI/OSC」タブに、受信中の RGB の色と、最後に受信したフレーズが表示されます

BLT 側の設定例です。BLT の式は Clojure で記述します。関数の名前などは BLT のバージョンで変わる場合があるため、BLT のドキュメントの「Expressions」「Shows」も確認します。

```clojure
;; トリガーの Global Setup: OSCの送信先。このアプリのPCの IPアドレスとポート
(swap! globals assoc :dmx (osc/osc-client "127.0.0.1" 9000))

;; トリガーの Tracked Update: 再生中、状態が届くたびに動く。Watch は Master Player にする
;; 遅延を打ち消すため、LEAD 秒先の波形の色を読み、「LEAD 秒後にこの色」として送信する
(let [lead   0.3     ; 先読みする秒数。状態が届く間隔の約0.2秒より長くする
      light  0.05    ; DMXの送信や機材の反応で、照明が遅れて点灯するぶんの秒数
      n      (.getDeviceNumber status)
      ms     (.getTimeFor (org.deepsymmetry.beatlink.data.TimeFinder/getInstance) n)
      speed  (org.deepsymmetry.beatlink.Util/pitchToMultiplier (.getPitch status))
      detail (.getLatestDetailFor (org.deepsymmetry.beatlink.data.WaveformFinder/getInstance) n)]
  (when (and detail (.isPlaying status) (pos? ms))
    ;; 曲の中の時間は再生速度のぶん速く進むので、先読みする量にも速度を掛ける
    (let [ahead (+ ms (* lead 1000 speed))
          start (org.deepsymmetry.beatlink.Util/timeToHalfFrame ahead)
          segs  (range (max 0 (- start 8)) (min (+ start 8) (.getFrameCount detail)))  ; その前後 約0.1秒を平均する
          cols  (map #(.segmentColor detail % false) segs)
          avg   (fn [f] (/ (reduce + (map f cols)) (max 1 (count cols)) 255.0))
          ;; 0〜31 の波形の高さの平均を 0〜1 にする
          size  (/ (reduce + (map #(.segmentHeight detail % false) segs)) (max 1 (count segs)) 31.0)]
      (when (seq cols)
        (osc/osc-send (:dmx @globals) "/dmx/main/rgb/at"
                      (float (avg #(.getRed %))) (float (avg #(.getGreen %))) (float (avg #(.getBlue %)))
                      (float (- lead light)))
        (osc/osc-send (:dmx @globals) "/dmx/level/at" (float (min 1.0 size)) (float (- lead light)))))))
```

フレーズは BLT の Show にサビ用・イントロ用などの Phrase Trigger を作成し、その「Started」の式で送信します。

```clojure
(osc/osc-send (:dmx @globals) "/dmx/phrase" "chorus")
```

- 波形の色は rekordbox で解析した曲の RGB カラー波形から取得します。3バンド波形の曲では色の意味が異なります
- 波形の色には暗い箇所や白に近い箇所もあります。鮮やかな色にしたいときは、BLT の式で彩度・明るさを上げてから送信します

## TechnoTUT ネットワークの BLT の利用

TechnoTUT ネットワークには、Beat Link Trigger が動作している環境があります。この環境を利用すれば、dmxctl の PC に BLT を導入する必要はありません。環境の利用方法は [Beat Link Trigger の案内](https://network.technotut.net/service/beatlinktrigger/) にあります。

```mermaid
flowchart LR
    DJ["CDJ / XDJ"] -- "Pro DJ Link" --> BLT["BLT<br>TechnoTUT ネットワークのコンテナ<br>Debian のデスクトップ"]
    BLT -- "テンポ・拍<br>Ableton Link。Carabiner で設定済み" --> PC["dmxctl の PC"]
    BLT -- "波形の色・大きさ・フレーズ<br>OSC、ポート 9000" --> PC
```

### 1. BLT の起動

案内のページの手順です。

1. TechnoTUT ネットワークに接続します
2. 次のいずれかで、BLT の環境に接続します
   - ブラウザの noVNC: `http://web.blt.svc.technotut.net/vnc.html`
   - RDP: `rdp.blt.svc.technotut.net`
   - VNC: `blt.svc.technotut.net:5901`
3. デスクトップの `blt-start.sh` を実行します。停止したときはウィンドウを閉じて再度実行します

### 2. Ableton Link によるテンポの一致

この BLT は、DJ 機器と接続すると Carabiner で Link に接続し、マスタープレイヤーのテンポに合わせて小節の頭まで一致させる設定です。Came Online の式で設定しています。dmxctl 側はテンポの元を「Ableton Link」にするのみです。`dmxctl headless` なら自動で Link になります。

上部の BPM の横が `Link 1` 以上なら、接続されています。`Link 0` のままなら、マルチキャスト通信が dmxctl の PC へ届いていません。この場合は下の Beat の式で拍を OSC で送信します。

### 3. BLT へのトリガーの追加

色・明るさ・フレーズを dmxctl へ送信するトリガーです。BLT の Triggers のウィンドウでトリガーを1つ作成し、Watch を Master Player にして、次の式を入力します。`<dmxctlのIP>` は、dmxctl を動作させている PC の、TechnoTUT ネットワークでの IP アドレスです。OSC のポートは画面で設定したもので、既定は 9000 です。

Setup の式です。トリガーを作成したときと、BLT を起動したときに動作します。

```clojure
(swap! locals assoc :dmx (osc/osc-client "<dmxctlのIP>" 9000))
```

Tracked Update の式は、再生中に状態が届くたびに動作します。[Beat Link Trigger との連携](#beat-link-trigger-との連携) の、先読みで波形の色・大きさを送信する式を利用します。ただし、2か所ある `(:dmx @globals)` を `(:dmx @locals)` に置換します。

Beat の式は拍ごとに動作します。**`Link 0` のときのみ** 入力します。Link が届いていれば不要です。

```clojure
;; Link の代わりに、テンポを送信し、小節の頭で頭出しする
(osc/osc-send (:dmx @locals) "/dmx/bpm" (float effective-tempo))
(when (= beat-within-bar 1)
  (osc/osc-send (:dmx @locals) "/dmx/resync"))
```

Shutdown の式です。トリガーを削除したときと、BLT を終了するときに動作します。

```clojure
(osc/osc-close (:dmx @locals))
```

フレーズは BLT の Show に Phrase Trigger を作成し、その「Started」の式で送信します。送信先は `(:dmx @locals)` ではなく、Show の Global Setup で作成したものを利用します。

```clojure
(osc/osc-send (:dmx @globals) "/dmx/phrase" "chorus")
```

### 4. dmxctl の起動

- 画面のある PC では「MIDI/OSC」タブで「OSCを受信」を ON にし、「オート」タブで「オート」を ON にします
- モニターの無い Linux では `./scripts/linux/install-headless.sh --no-blt` で dmxctl のみを常駐させます。詳細は [モニターの無い Linux でのオート](auto.md#モニターの無い-linux-でのオート)

BLT の停止中や DJ 機器の非再生時は薄い水色で待機し、BLT を再起動すると自動で復帰します。

### 注意点

- 案内のページが参照している BLT のユーザーガイドはバージョン 0.6.3 です。BLT のバージョンが古いと、波形の色を取得する `segmentColor` や、BLT 7 以降の Show の Phrase Trigger を利用できない場合があります。BLT のバージョンは BLT のメニューの About で確認します。利用できないときは、Link のテンポと、波形の大きさ・拍のみで動作させます。オートは、フレーズが届かない曲では波形の大きさで見た目を選択します
- dmxctl の PC のファイアウォールで、OSC の UDP 9000 と Link の UDP 20808 の受信を許可します
