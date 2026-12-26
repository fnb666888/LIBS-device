#include <QtNetwork>
#include <QtWidgets>
#include <cmath>
#include <functional>
using J = QJsonObject;
using A = QJsonArray;
using V = QJsonValue;
using Callback = std::function<void(J)>;
static QString val(V x, QString suffix = {}) {
    if (x.isBool())
        return x.toBool() ? "是" : "否";
    if (x.isDouble())
        return (suffix == "%" ? QString::number(x.toDouble(), 'f', 1)
                              : QString::number(x.toDouble(), 'g', 10)) +
               suffix;
    if (x.isString() && !x.toString().isEmpty())
        return x.toString() + suffix;
    return "—";
}
static QString date(V x, QString fmt = "MM-dd  HH:mm:ss") {
    return x.toInteger() > 0 ? QDateTime::fromSecsSinceEpoch(x.toInteger()).toString(fmt) : "—";
}
static QString pretty(J j) {
    return QString::fromUtf8(QJsonDocument(j).toJson(QJsonDocument::Indented));
}
static QLabel *label(QString text = {}, QString name = {}) {
    auto *l = new QLabel(text);
    l->setTextFormat(Qt::PlainText);
    l->setObjectName(name);
    l->setTextInteractionFlags(Qt::TextSelectableByMouse);
    return l;
}
static QPushButton *button(QString text, std::function<void()> fn, bool primary = false) {
    auto *b = new QPushButton(text);
    b->setCursor(Qt::PointingHandCursor);
    if (primary)
        b->setObjectName("primary");
    QObject::connect(b, &QPushButton::clicked, b, fn);
    return b;
}
static QPlainTextEdit *reader() {
    auto *w = new QPlainTextEdit;
    w->setReadOnly(true);
    w->setLineWrapMode(QPlainTextEdit::WidgetWidth);
    return w;
}
static QVBoxLayout *block(QBoxLayout *parent, QString name, int stretch = 0) {
    auto *card = new QFrame;
    card->setObjectName("card");
    auto *l = new QVBoxLayout(card);
    l->setContentsMargins(16, 13, 16, 14);
    l->setSpacing(9);
    if (!name.isEmpty())
        l->addWidget(label(name, "heading"));
    parent->addWidget(card, stretch);
    return l;
}
static QTableWidget *grid(QStringList cols) {
    auto *t = new QTableWidget(0, cols.size());
    t->setHorizontalHeaderLabels(cols);
    t->verticalHeader()->hide();
    t->horizontalHeader()->setDefaultAlignment(Qt::AlignLeft | Qt::AlignVCenter);
    t->setSelectionBehavior(QAbstractItemView::SelectRows);
    t->setSelectionMode(QAbstractItemView::SingleSelection);
    t->setEditTriggers(QAbstractItemView::NoEditTriggers);
    t->setShowGrid(false);
    t->setAlternatingRowColors(true);
    t->setWordWrap(false);
    t->setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);
    t->horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
    t->horizontalHeader()->setSectionResizeMode(cols.size() - 1, QHeaderView::Stretch);
    return t;
}
static void row(QTableWidget *t, QStringList cells, int accent = -1, QColor color = QColor("#007d70")) {
    int r = t->rowCount();
    t->insertRow(r);
    int i = 0;
    for (const auto &text : cells) {
        auto *it = new QTableWidgetItem(text);
        it->setToolTip(text);
        if (i == accent) {
            it->setForeground(color);
            QFont f = it->font();
            f.setBold(true);
            it->setFont(f);
        }
        t->setItem(r, i++, it);
    }
}
class Plot : public QWidget {
  public:
    QVector<QPointF> pts;
    Plot() {
        setMinimumHeight(90);
    }
    void paintEvent(QPaintEvent *) override {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        QRectF a = rect().adjusted(38, 11, -13, -24);
        double max = 120;
        for (auto pt : pts)
            max = qMax(max, pt.y() + 10);
        auto y = [&](double v) { return a.bottom() - a.height() * v / max; };
        for (int v : {0, 60, 100}) {
            p.setPen(QPen(v == 60 ? QColor("#e7a069") : QColor("#d9e3ea"), 1, Qt::DashLine));
            p.drawLine(QPointF(a.left(), y(v)), QPointF(a.right(), y(v)));
            p.setPen(QColor("#61778c"));
            p.drawText(QRectF(0, y(v) - 10, 35, 20), Qt::AlignVCenter, QString::number(v) + "%");
        }
        p.drawText(QRectF(a.left(), a.bottom() + 3, a.width(), 20), Qt::AlignLeft, "窗口起点");
        p.drawText(QRectF(a.left(), a.bottom() + 3, a.width(), 20), Qt::AlignRight, "30 min");
        if (pts.isEmpty()) {
            p.fillRect(QRectF(a.left(), a.center().y() - 15, a.width(), 30), QColor("#ffffff"));
            p.drawText(a, Qt::AlignCenter, "此时段暂无可比强度");
            return;
        }
        QPointF last;
        double prev = -10;
        for (auto pt : pts) {
            QPointF pixel(a.left() + a.width() * pt.x() / 30., y(pt.y()));
            p.setPen(QPen(QColor("#087e79"), 2));
            if (pt.x() - prev < 1.7)
                p.drawLine(last, pixel);
            p.setPen(Qt::NoPen);
            p.setBrush(QColor(pt.y() < 60 ? "#c04829" : "#087e79"));
            p.drawEllipse(pixel, 3, 3);
            last = pixel;
            prev = pt.x();
        }
    }
};
class Desk : public QWidget {
    QNetworkAccessManager net;
    QStackedWidget *pages = new QStackedWidget;
    QButtonGroup navigation;
    QLabel *title = label({}, "title"), *station = label({}, "station"),
           *status = label("正在连接接收服务…", "banner"), *mode = label({}, "station"),
           *notice = label({}, "error"), *strength = label({}, "heading"), *timeNote = label({}, "muted");
    QLabel *metrics[4], *meta[4];
    QComboBox *windows = new QComboBox, *issues = new QComboBox, *slices = new QComboBox;
    QTableWidget *devices = grid({"设备", "接口", "状态", "末次回读"}),
                 *faults = grid({"编号", "子系统", "故障位置", "可能原因"}),
                 *tickets = grid({"工单", "状态", "起始时段", "调查内容"});
    QPlainTextEdit *diagnosis = reader(), *chat = reader(), *caseBody = reader(), *knowledge = reader(),
                   *raw = reader(), *log = reader();
    QLineEdit *question = new QLineEdit, *search = new QLineEdit, *note = new QLineEdit,
              *endpoint = new QLineEdit, *model = new QLineEdit, *key = new QLineEdit;
    QCheckBox *agree = new QCheckBox("允许将设备状态、诊断证据与提问发送到以上模型服务"),
              *automatic = new QCheckBox("归档时自动巡检");
    QPushButton *askButton = nullptr;
    Plot *plot = new Plot;
    J state, host, ctx, kb, source, shot;
    A allCases, matched, groups, questions, answers;
    qint64 start = 0;
    int generation = 0;
    bool busy = false;
    void api(QString path, Callback cb, J body = {}, std::function<void()> done = {}) {
        QNetworkRequest req(QUrl("http://127.0.0.1:8792/v1/" + path));
        req.setRawHeader("X-Libs-Monitor", "local");
        req.setTransferTimeout(95000);
        req.setHeader(QNetworkRequest::ContentTypeHeader, "application/json");
        QNetworkReply *reply = body.isEmpty()
                                   ? net.get(req)
                                   : net.post(req, QJsonDocument(body).toJson(QJsonDocument::Compact));
        connect(reply, &QNetworkReply::finished, this, [=] {
            auto bytes = reply->readAll();
            reply->deleteLater();
            if (done)
                done();
            if (reply->error() != QNetworkReply::NoError) {
                QString error = bytes.isEmpty() ? reply->errorString() : QString::fromUtf8(bytes);
                notice->setText(path.section('?', 0, 0) + "  ·  " + error.left(110));
                notice->show();
                if (path.startsWith("status") || path == "ipc") {
                    status->setText("接收服务未刷新   /   以下保留上次读数");
                    status->setStyleSheet("background:#fff0df;color:#943500");
                }
                return;
            }
            cb(QJsonDocument::fromJson(bytes).object());
        });
    }
    QVBoxLayout *page(QString name) {
        int i = pages->count();
        auto *b = new QPushButton(QString("  %1     %2").arg(i + 1, 2, 10, QChar('0')).arg(name));
        b->setCheckable(true);
        b->setCursor(Qt::PointingHandCursor);
        b->setObjectName("nav");
        navigation.addButton(b, i);
        side->addWidget(b);
        connect(b, &QPushButton::clicked, this, [=] {
            pages->setCurrentIndex(i);
            title->setText(name);
            if (i == 3)
                loadCases();
            if (i == 6)
                loadProvider();
        });
        auto *w = new QWidget;
        auto *l = new QVBoxLayout(w);
        l->setContentsMargins(0, 0, 0, 0);
        l->setSpacing(12);
        pages->addWidget(w);
        return l;
    }
    QVBoxLayout *side = nullptr;
    void dashboard() {
        auto *l = page("整机值守");
        auto *k = new QHBoxLayout;
        l->addLayout(k);
        QStringList captions = {"工控机心跳", "测量门禁", "激光工作态", "光谱强度"};
        for (int i = 0; i < 4; i++) {
            auto *c = block(k, {}, 1);
            c->addWidget(label(captions[i], "muted"));
            metrics[i] = label("—", "metric");
            meta[i] = label("—", "muted");
            c->addWidget(metrics[i]);
            c->addWidget(meta[i]);
        }
        auto *mid = new QHBoxLayout;
        l->addLayout(mid, 1);
        auto *left = block(mid, "设备链路    /    双击查看参数", 6);
        left->addWidget(devices);
        devices->verticalHeader()->setDefaultSectionSize(36);
        connect(devices, &QTableWidget::cellDoubleClicked, this, [this](int r, int) {
            QStringList keys = {"laser",       "spectrometer_channels", "motor",
                                "rangefinder", "air_conditioner",       "indicator",
                                "ipc"};
            QString k = keys.value(r);
            J details = {
                {"sample_at", date(shot["at"])},
                {"health",
                 shot["status"].toObject()["health"].toObject()[r == 1 ? QString("spectrometer") : k]},
                {"readings",
                 r == 5 ? shot["status"].toObject().value(k) : shot["diagnostics"].toObject().value(k)}};
            if (r < 2)
                details["settings"] =
                    shot["settings"].toObject()["groups"].toObject()[r ? QString("spectrometer") : k];
            QDialog dlg(this);
            dlg.resize(540, 500);
            dlg.setWindowTitle(devices->item(r, 0)->text() + " · 回读与配置");
            auto *box = new QVBoxLayout(&dlg);
            auto *view = reader();
            box->addWidget(view);
            view->setPlainText(pretty(details));
            dlg.exec();
        });
        auto *r = new QVBoxLayout;
        mid->addLayout(r, 4);
        auto *upper = block(r, {}, 1);
        upper->addWidget(strength);
        upper->addWidget(plot, 1);
        upper->addWidget(label("每分钟最低相对强度   ·   虚线 60%", "muted"));
        auto *lower = block(r, "排查优先级   /   Top 3", 1);
        lower->addWidget(log);
        lower->addWidget(button("查看证据与研判   →", [this] { navigation.button(1)->click(); }));
    }
    void otherPages() {
        auto *d = block(page("告警研判"), "异常记录与排查位置", 1);
        d->addWidget(issues);
        d->addWidget(diagnosis);
        connect(issues, &QComboBox::currentIndexChanged, this, [this] { renderIssues(); });
        auto *ops = new QHBoxLayout;
        d->addLayout(ops);
        ops->addWidget(button("转入工单", [this] {
            navigation.button(3)->click();
            note->setText(issues->currentText());
        }));
        ops->addStretch();
        ops->addWidget(button(
            "运行模型复核",
            [this] {
                if (!start)
                    return;
                auto t = start;
                api("analysis",
                    [=](J) {
                        if (start == t)
                            refresh(true);
                    },
                    {{"start", start}});
            },
            true));
        auto *c = block(page("交互诊断"), "S2    /    对话绑定所选回传时段", 1);
        c->addWidget(chat);
        auto *quick = new QHBoxLayout;
        c->addLayout(quick);
        for (auto q : {"为什么出现弱光？", "触发链路如何排查？", "变频器为什么不转？"})
            quick->addWidget(button(q, [=] {
                question->setText(q);
                question->setFocus();
            }));
        quick->addWidget(button("新对话", [this] { clearChat(); }));
        auto *send = new QHBoxLayout;
        c->addLayout(send);
        question->setPlaceholderText("输入故障现象、部件或参数…");
        question->setMaxLength(900);
        send->addWidget(question);
        askButton = button("发送", [this] { ask(); }, true);
        send->addWidget(askButton);
        connect(question, &QLineEdit::returnPressed, askButton, &QPushButton::click);
        auto *t = block(page("调查工单"), "工单与现场反馈", 1);
        t->addWidget(tickets, 3);
        t->addWidget(caseBody, 2);
        connect(tickets, &QTableWidget::itemSelectionChanged, this, [this] { showCase(); });
        note->setPlaceholderText("填写新工单标题、核查结果或关闭说明");
        note->setMaxLength(900);
        t->addWidget(note);
        auto *buttons = new QHBoxLayout;
        t->addLayout(buttons);
        buttons->addWidget(button("定位原帧", [this] {
            auto v = allCases.at(tickets->currentRow()).toObject();
            if (v.isEmpty())
                return;
            pin(v["start"].toInteger());
            navigation.button(1)->click();
        }));
        buttons->addStretch();
        for (auto a : {"open", "note", "close"})
            buttons->addWidget(button(
                QString(a) == "open"   ? "新建工单"
                : QString(a) == "note" ? "记录核查"
                                       : "关闭工单",
                [=] {
                    auto id = allCases.at(tickets->currentRow()).toObject()["id"];
                    if (note->text().trimmed().isEmpty()) {
                        note->setFocus();
                        return;
                    }
                    api("cases",
                        [this](J) {
                            note->clear();
                            loadCases();
                            refresh(true);
                        },
                        {{"id", id}, {"start", start}, {"action", a}, {"note", note->text()}});
                },
                QString(a) == "note"));
        auto *k = block(page("设备知识"), "整机逻辑与故障位置库", 1);
        search->setPlaceholderText("搜索：弱光、触发、串口、冷却、故障码…");
        k->addWidget(search);
        k->addWidget(faults, 3);
        k->addWidget(knowledge, 2);
        connect(search, &QLineEdit::textChanged, this, [this] { filter(); });
        connect(faults, &QTableWidget::itemSelectionChanged, this, [this] { detail(); });
        auto *f = block(page("回传与参数"), "数据溯源   /   选择顶部时段回看", 1);
        slices->addItems({"末次快照与设备参数", "完整半小时帧", "模型上下文与证据", "本机心跳与强度摘要",
                          "模型巡检记录"});
        f->addWidget(slices);
        f->addWidget(raw);
        connect(slices, &QComboBox::currentIndexChanged, this, [this] { showRaw(); });
        auto *exp = new QHBoxLayout;
        f->addLayout(exp);
        exp->addStretch();
        exp->addWidget(button("导出当前记录", [this] {
            QString path = QFileDialog::getSaveFileName(
                this, "导出记录", QString("monitor-%1.json").arg(start), "JSON (*.json)");
            if (path.isEmpty())
                return;
            QSaveFile out(path);
            if (!out.open(QIODevice::WriteOnly) || out.write(raw->toPlainText().toUtf8()) < 0 ||
                !out.commit())
                QMessageBox::warning(this, "导出失败", out.errorString());
        }));
        auto *p = block(page("API 与模型"), "S2 模型服务   /   Chat Completions", 1);
        auto *form = new QFormLayout;
        form->setVerticalSpacing(16);
        p->addLayout(form);
        form->addRow("服务地址", endpoint);
        form->addRow("模型 ID", model);
        key->setEchoMode(QLineEdit::Password);
        form->addRow("API Key", key);
        p->addWidget(agree);
        p->addWidget(automatic);
        p->addWidget(
            label("原始光谱留在工控机。模型接收强度摘要、运行上下文、异常和相关工单。", "muted"));
        auto *bar = new QHBoxLayout;
        p->addLayout(bar);
        bar->addWidget(button("停用模型", [this] { editProvider("disable"); }));
        bar->addStretch();
        bar->addWidget(button("测试连接", [this] { editProvider("test"); }));
        bar->addWidget(button("保存并启用", [this] { editProvider("save"); }, true));
        p->addStretch();
        p->addWidget(label("接收服务   127.0.0.1:8792    /    本机只读监测接口    ·    LDX2", "muted"));
    }
    void clearChat() {
        questions = {};
        answers = {};
        chat->setPlainText("已绑定：" + date(start) + "   /   " +
                           (state["cloud_enabled"].toBool() ? "模型分析" : "本地知识检索"));
    }
    static QString paragraphs(J answer) {
        QStringList out;
        for (V v : answer["paragraphs"].toArray()) {
            J p = v.toObject();
            QStringList refs;
            for (V r : p["cites"].toArray())
                refs << r.toString();
            out << p["text"].toString() + "  〔" + refs.join(" · ") + "〕";
        }
        return out.join("\n\n");
    }
    static QString ranked(A list) {
        QStringList lines;
        int n = 0;
        for (V v : list) {
            J h = v.toObject();
            lines << QString("%1   %2\n%3\n核查：%4")
                         .arg(++n)
                         .arg(val(h["location"]), val(h["cause"]), val(h["check"]));
            if (n == 3)
                break;
        }
        return lines.join("\n\n");
    }
    void ask() {
        QString q = question->text().trimmed();
        if (!start || q.isEmpty() || busy)
            return;
        busy = true;
        askButton->setEnabled(false);
        askButton->setText("分析中");
        qint64 t = start;
        pin(t);
        question->clear();
        chat->appendPlainText("\n工程师    " + q);
        api(
            "ask",
            [=](J a) {
                if (t != start)
                    return;
                QString text = paragraphs(a);
                if (a["fallback"].toBool()) {
                    text = localFacts(q);
                    if (text.trimmed().isEmpty()) text = val(a["summary"]);
                }
                if (a["show_checks"].toBool()) {
                    if (a["investigations"].toArray().isEmpty() && !a["related"].toArray().isEmpty())
                        text += "\n\n可能的核查位置\n" + ranked(a["related"].toArray());
                    for (V v : a["investigations"].toArray()) {
                        J g = v.toObject();
                        text += "\n\n" + val(g["title"]) + (g["recovered"].toBool() ? "  ·  已恢复" : "") +
                                "\n" + ranked(g["top3"].toArray());
                    }
                }
                chat->appendPlainText("\n" + text);
                questions.append(q);
                answers.append(text.left(1400));
                if (questions.size() > 4) {
                    questions.removeFirst();
                    answers.removeFirst();
                }
            },
            {{"start", t},
             {"question", q},
             {"previous_questions", questions},
             {"previous_answers", answers}},
            [this] {
                busy = false;
                askButton->setEnabled(true);
                askButton->setText("发送");
            });
    }
    QString localFacts(QString q) {
        QStringList lines;
        for (int i = 0; i < devices->rowCount(); i++) {
            auto name = devices->item(i, 0)->text();
            if (q.contains(name.left(2)) || q.contains("整机") || (i == 2 && q.contains("电机")) ||
                (i == 4 && q.contains("温度")))
                lines << name + "   " + devices->item(i, 1)->text() + "  " + devices->item(i, 3)->text();
        }
        for (V v : ctx["records"].toArray()) {
            auto h = v.toObject();
            auto k = h["id"].toString();
            if ((q.contains("联锁") && k == "kb:laser") ||
                ((q.contains("强度") || q.contains("弱光")) && k == "kb:intensity") ||
                (q.contains("流程") && k == "kb:sequence") ||
                (q.contains("触发") && k == "kb:spectrometer") || (q.contains("参数") && k == "settings"))
                lines << val(h["text"]);
        }
        return lines.join("\n");
    }
    void detail() {
        auto h = matched.at(faults->currentRow()).toObject();
        QStringList lines;
        if (!h.isEmpty())
            lines << val(h["location"]) + "    /    " + val(h["cause"]) << "现场核查：" + val(h["check"]);
        else
            lines << "设计依据与运行逻辑   /   " + val(kb["version"]);
        for (auto v : kb["knowledge"].toObject())
            lines << v.toString();
        knowledge->setPlainText(lines.join("\n\n"));
    }
    void filter() {
        matched = {};
        faults->setRowCount(0);
        for (V v : kb["faults"].toArray()) {
            auto h = v.toObject();
            if (!pretty(h).contains(search->text(), Qt::CaseInsensitive))
                continue;
            matched.append(h);
            row(faults, {val(h["id"]), val(h["group"]), val(h["location"]), val(h["cause"])}, 0);
        }
        detail();
    }
    void showRaw() {
        J obj;
        switch (slices->currentIndex()) {
        case 0:
            obj = shot;
            break;
        case 1:
            obj = source;
            break;
        case 2:
            obj = ctx;
            break;
        case 3:
            obj = host;
            break;
        default:
            obj = state["cloud"].toObject();
        }
        QString text = pretty(obj);
        if (raw->toPlainText() != text)
            raw->setPlainText(text);
    }
    void showCase() {
        J c = allCases.at(tickets->currentRow()).toObject();
        QStringList lines;
        if (!c.isEmpty()) {
            lines << val(c["title"]) + "    /    " + val(c["source"]);
            for (V u : c["updates"].toArray())
                lines << date(u["at"]) + "    " + val(u["note"]);
            lines << pretty(c["evidence"].toObject());
        }
        caseBody->setPlainText(lines.join("\n"));
    }
    void loadCases() {
        api("cases", [this](J j) {
            if (j["items"].toArray() == allCases)
                return;
            allCases = j["items"].toArray();
            tickets->setRowCount(0);
            QMap<QString, QString> names = {
                {"open", "待检查"}, {"review", "待复核"}, {"closed", "已关闭"}, {"recovered", "已恢复"}};
            for (V v : allCases) {
                auto c = v.toObject();
                row(tickets,
                    {val(c["id"]), names.value(val(c["state"])), date(c["start"]), val(c["title"])}, 1);
            }
            if (!allCases.isEmpty())
                tickets->selectRow(0);
            else
                showCase();
        });
    }
    void loadProvider() {
        api("model-provider", [this](J v) {
            endpoint->setText(val(v["endpoint"]));
            model->setText(val(v["model"]));
            agree->setChecked(v["allow_data_send"].toBool());
            automatic->setChecked(v["auto"].toBool());
            key->clear();
            key->setPlaceholderText(v["key_configured"].toBool() ? "已配置，留空沿用" : "填写服务商密钥");
        });
    }
    void editProvider(QString act) {
        api("model-provider",
            [=](J) {
                if (act != "test") {
                    loadProvider();
                    refresh(true);
                }
                QMessageBox::information(this, "模型服务", act == "test" ? "连接测试通过" : "配置已更新");
            },
            {{"endpoint", endpoint->text()},
             {"api_key", key->text()},
             {"model", model->text()},
             {"auto", automatic->isChecked()},
             {"allow_data_send", agree->isChecked()},
             {"action", act}});
    }
    void renderIssues() {
        J g = groups.at(issues->currentIndex()).toObject();
        QString text = g["live"].toBool()
                           ? QString("实时心跳预警，先按本地候选核查；模型巡检基于正式半小时归档。")
                           : paragraphs(state["cloud"].toObject());
        if (!g.isEmpty()) {
            text += "\n" + date(g["at"]) + "   " + val(g["title"]) + "   /   " +
                    (g["source"] == "model" ? "模型排序" : "本地规则排序") + "\n依据：" +
                    val(g["basis"]) + "\n\n" + ranked(g["top3"].toArray());
        }
        if (text.trimmed().isEmpty())
            text =
                val(state["report"].toObject()["summary"]) + "\n\n没有可定位的异常，暂不生成故障排名。";
        diagnosis->setPlainText(text.trimmed());
        QStringList lines;
        for (V v : groups.at(0)["top3"].toArray())
            lines << QString::number(lines.size() + 1) + "    " + val(v["location"]);
        if (lines.isEmpty())
            lines << "暂无可定位的异常" << "有异常时，按证据列出优先排查位置。";
        else
            lines.prepend(val(groups.at(0)["title"]) +
                          (groups.at(0)["recovered"].toBool() ? " · 已恢复" : ""));
        log->setPlainText(lines.join("\n"));
    }
    void updateContext() {
        groups = state["cloud"].toObject()["investigations"].toArray();
        if (groups.isEmpty())
            groups = ctx["investigations"].toArray();
        if (!windows->currentData().toLongLong() && host["alert"].isObject()) {
            auto alert = host["alert"].toObject();
            alert["live"] = true;
            alert["title"] = "实时心跳 · 光谱相对强度偏弱";
            groups.prepend(alert);
        }
        issues->clear();
        for (V v : groups)
            issues->addItem((v["recovered"].toBool()   ? "已恢复   /   "
                             : v["confirmed"].toBool() ? "已确认   /   "
                                                       : "待核实   /   ") +
                            val(v["title"]) + "     " + date(v["at"]));
        if (groups.isEmpty())
            issues->addItem("所选时段   /   暂无故障排名");
        renderIssues();
        showRaw();
    }
    void render() {
        auto r = state["report"].toObject(), s = shot["status"].toObject(),
             d = shot["diagnostics"].toObject(), l = d["laser"].toObject(), m = d["motor"].toObject(),
             a = d["air_conditioner"].toObject(), rf = d["rangefinder"].toObject();
        bool fresh = host["fresh"].toBool(), live = windows->currentData().toLongLong() == 0,
             late = state["link"].toObject()["state"] == "overdue";
        station->setText(val(state["station"]));
        mode->setText(state["cloud_enabled"].toBool() ? "S2   模型已启用" : "S2   本地规则");
        QString msg = state["preview"].toBool() ? "接入预览，等待正式归档"
                      : r.isEmpty()             ? "尚未接收正式回传"
                                                : val(r["summary"]);
        status->setText((!live  ? "历史回看    /    "
                         : late ? "回传逾期    /    "
                                : "值守    /    ") +
                        msg);
        bool warn = late || r["state"] != "normal";
        status->setStyleSheet(warn ? "background:#fff0df;color:#91400b"
                                   : "background:#dff3ed;color:#096858");
        timeNote->setText("末次快照  " + date(shot["at"]) + "     接收  " + date(state["received"]));
        metrics[0]->setText(fresh ? "在线" : "过期 / 未收");
        meta[0]->setText("当前  " + date(host["at"], "HH:mm:ss"));
        metrics[1]->setText(!s["gate"].toObject()["allowed"].isBool()  ? "未知"
                            : s["gate"].toObject()["allowed"].toBool() ? "已放行"
                                                                       : "未放行");
        meta[1]->setText("采集运行  " + val(shot["measurement"].toObject()["running"]));
        QStringList work = {"待机", "工作放电", "自适应", "工作未放电"};
        metrics[2]->setText(work.value(l["work_state"].toInt(-1), "未知"));
        meta[2]->setText("累计放电  " + val(l["discharge_counter"]));
        bool heartbeat = live && fresh && host["ipc"].toObject()["intensity"].isObject();
        J light = heartbeat ? host["ipc"].toObject()["intensity"].toObject() : d["intensity"].toObject();
        QMap<QString, QString> states = {{"reset", "重建基线"},
                                         {"idle", "未采集"},
                                         {"unavailable", "数据不足"},
                                         {"learning", "基线学习"},
                                         {"weak", "强度偏弱"}};
        bool weak = light["alarm"].toBool() || light["opened"].toBool();
        metrics[3]->setText(weak ? "弱光告警"
                                 : states.value(val(light["state"]), val(light["min_ratio_pct"], "%")));
        metrics[3]->setStyleSheet(weak ? "color:#c44920" : "");
        meta[3]->setText((heartbeat ? "心跳  " : "快照  ") + val(light["frames"], " 帧"));
        strength->setText("相对强度   /   所选时段");
        if (weak && heartbeat) {
            status->setText("弱光告警    /    " + date(host["at"]) + "    请核对收光、聚焦和激发链路");
            status->setStyleSheet("background:#ffe7dd;color:#a63713");
        }
        devices->setRowCount(0);
        auto add = [&](QString name, QString k, QString read) {
            J h = s["health"][k].toObject();
            bool ok = h["opened"].toBool();
            QString alarm;
            auto map = r["issues"].toObject();
            for (auto it = map.begin(); it != map.end(); ++it) {
                V i = it.value();
                QString norm = QMap<QString, QString>{{"motor", "vfd"},
                                                      {"spectrometer", "spectrometers"},
                                                      {"indicator", "lamp"}}
                                   .value(k, k);
                if (i["device"] == norm && !i["recovered"].toBool())
                    alarm = i["kind"] == "unknown" ? "缺数据" : "需核查";
            }
            row(devices,
                {name, k == "spectrometer" ? "USB" : val(h["endpoint"]),
                 !alarm.isEmpty() ? alarm
                 : ok             ? "已打开"
                 : h.isEmpty()    ? "未知"
                                  : "未打开",
                 read},
                2, ok && alarm.isEmpty() ? QColor("#05766a") : QColor("#b94716"));
        };
        add("激光器", "laser",
            "故障位 " + val(l["fault_bits"]) + "   联锁 " +
                (l["interlock_1"].isBool() && l["interlock_2"].isBool()
                     ? (l["interlock_1"].toBool() && l["interlock_2"].toBool() ? "闭合" : "断开")
                     : "未知"));
        auto ch = d["spectrometer_channels"].toArray();
        add("光谱仪", "spectrometer", val(ch.at(0)["serial"]) + "   " + val(ch.at(0)["pixels"], " px"));
        add("变频器", "motor",
            val(m["frequency_hz"], " Hz") + "   停稳 " + val(m["stopped"]) + "   码 " +
                val(m["fault_code"]));
        add("测距仪", "rangefinder",
            val(rf["distance_mm"], " mm") + "   置信度 " + val(rf["confidence_percent"], "%"));
        add("空调", "air_conditioner",
            val(a["temperature_c"], " ℃") + "   湿度 " +
                (a["humidity_percent"] == 0 ? "0 待核" : val(a["humidity_percent"], "%")));
        add("声光灯", "indicator",
            (s["indicator"].toObject()["intent"] == "ready_green"
                 ? QString("就绪绿灯")
                 : val(s["indicator"].toObject()["intent"])) +
                "   核验 " + val(s["indicator"].toObject()["applied"]));
        row(devices, {"工控机", "IPC", s["running"].toBool() ? "运行中" : "未知",
                      "CPU " + val(d["ipc"].toObject()["cpu_pct"], "%") + "   内存 " +
                          val(d["ipc"].toObject()["memory_pct"], "%")});
    }
    void pin(qint64 t) {
        int n = windows->findData(t);
        if (n < 0) {
            windows->addItem(date(t), t);
            n = windows->count() - 1;
        }
        windows->setCurrentIndex(n);
    }
    void refresh(bool force = false) {
        int id = ++generation;
        qint64 t = windows->currentData().toLongLong();
        notice->hide();
        api("history", [=](J v) {
            if (id != generation)
                return;
            QSignalBlocker mute(windows);
            windows->clear();
            windows->addItem("跟随最新回传", qint64(0));
            for (V n : v["windows"].toArray()) {
                windows->addItem(date(n, "MM-dd HH:mm") + " – " + date(n.toInteger() + 1800, "HH:mm"),
                                 n.toInteger());
            }
            if (t)
                pin(t);
        });
        api("ipc", [=](J v) {
            if (id != generation)
                return;
            bool update = host["alert"] != v["alert"];
            if (v["alert"].isObject() && !host["alert"].isObject()) {
                QApplication::beep();
                QApplication::alert(this, 15000);
            }
            host = v;
            if (update)
                updateContext();
            if (!state.isEmpty())
                render();
            if (slices->currentIndex() == 3)
                showRaw();
        });
        api("status" + (t ? QString("?start=%1").arg(t) : QString()), [=](J v) {
            if (id != generation)
                return;
            auto stamp = v["preview"].toBool() ? 0 : v["report"].toObject()["start"].toInteger();
            bool changed = start != stamp;
            bool reload = force || changed ||
                          v["cloud"].toObject()["at"] != state["cloud"].toObject()["at"] || ctx.isEmpty();
            state = v;
            start = stamp;
            shot = v["report"].toObject()["latest"].toObject();
            if (changed) {
                clearChat();
                ctx = {};
                source = {};
                plot->pts.clear();
                plot->update();
                updateContext();
            }
            render();
            askButton->setEnabled(start && !busy);
            if (!start || !reload)
                return;
            api(QString("context?start=%1").arg(start), [=](J v) {
                if (generation == id) {
                    ctx = v;
                    updateContext();
                }
            });
            api(QString("frames/%1").arg(start), [=](J v) {
                if (generation != id)
                    return;
                source = v;
                plot->pts.clear();
                for (V s : v["samples"].toArray()) {
                    auto ratio = s["diagnostics"].toObject()["intensity"].toObject()["min_ratio_pct"];
                    if (ratio.isDouble())
                        plot->pts.append(QPointF((s["at"].toInteger() - start) / 60., ratio.toDouble()));
                }
                plot->update();
                showRaw();
            });
        });
        if (kb.isEmpty())
            api("knowledge", [this](J v) {
                kb = v;
                filter();
            });
        if (pages->currentIndex() == 3)
            loadCases();
    }

  public:
    Desk() {
        setWindowTitle("LIBS-DX  ·  整机监控与诊断");
        resize(1360, 830);
        setMinimumSize(960, 580);
        net.setProxy(QNetworkProxy::NoProxy);
        setStyleSheet(R"(
            QWidget{font-family:'Microsoft YaHei UI','Microsoft YaHei';font-size:13px;color:#18334b;}
            QWidget#desk{background:#edf2f6;} QFrame#sidebar{background:#122a40;} QFrame#card{background:white;border:1px solid #dbe5ed;border-radius:7px;}
            QLabel#brand{color:white;font-size:23px;font-weight:700;} QLabel#station{color:#a7c1d2;font-size:12px;}
            QLabel#title{font-size:21px;font-weight:700;} QLabel#metric{font-size:21px;font-weight:700;color:#0d6e69;}
            QLabel#muted{color:#627789;font-size:12px;} QLabel#heading{font-size:15px;font-weight:700;}
            QLabel#banner{border-radius:5px;padding:10px 14px;font-weight:600;} QLabel#error{background:#ffede4;color:#a53d19;padding:6px;}
            QPushButton,QComboBox,QLineEdit{border:1px solid #cfdae3;background:#fff;padding:7px 11px;border-radius:5px;min-height:18px;}
            QPushButton:hover{background:#e3f4f3;color:#08605d;}QPushButton:disabled{color:#879cae;} QPushButton#primary{background:#007d76;color:white;border:none;padding:8px 21px;}
            QPushButton#nav{background:transparent;color:#c4d4e0;border:none;text-align:left;padding:12px 5px;font-size:14px;}
            QPushButton#nav:checked{background:#046e70;color:white;font-weight:700;}QPushButton#nav:hover{background:#24516a;}
            QTableWidget,QPlainTextEdit{background:white;alternate-background-color:#f5f8fa;border:none;selection-background-color:#d9eeed;selection-color:#12354c;}
            QPlainTextEdit{padding:2px;font-size:13px;} QTableWidget::item{padding:4px 7px;} QHeaderView::section{background:#eaf0f4;color:#49647b;border:none;padding:8px 7px;font-weight:600;}
            QScrollBar:vertical{width:10px;background:#edf2f6;}QScrollBar::handle:vertical{background:#b8c9d5;min-height:25px;border-radius:4px;}
        )");
        setObjectName("desk");
        auto *root = new QHBoxLayout(this);
        root->setContentsMargins(0, 0, 0, 0);
        root->setSpacing(0);
        auto *rail = new QFrame;
        rail->setObjectName("sidebar");
        rail->setFixedWidth(174);
        root->addWidget(rail);
        side = new QVBoxLayout(rail);
        side->setContentsMargins(14, 25, 14, 22);
        side->setSpacing(6);
        side->addWidget(label("  LIBS-DX", "brand"));
        side->addWidget(label("    仪器诊断工作台", "station"));
        side->addSpacing(23);
        auto *right = new QVBoxLayout;
        right->setContentsMargins(20, 17, 20, 17);
        right->setSpacing(12);
        root->addLayout(right, 1);
        auto *header = new QHBoxLayout;
        right->addLayout(header);
        header->addWidget(title);
        header->addSpacing(15);
        header->addWidget(timeNote);
        header->addStretch();
        header->addWidget(windows);
        header->addWidget(button("刷新", [this] { refresh(true); }));
        right->addWidget(status);
        right->addWidget(notice);
        notice->hide();
        right->addWidget(pages, 1);
        dashboard();
        otherPages();
        side->addStretch();
        side->addWidget(station);
        side->addWidget(mode);
        navigation.button(0)->click();
        windows->addItem("跟随最新回传", qint64(0));
        connect(windows, &QComboBox::currentIndexChanged, this, [this] { refresh(true); });
        auto *timer = new QTimer(this);
        connect(timer, &QTimer::timeout, this, [this] { refresh(); });
        timer->start(15000);
        refresh(true);
    }
    void capture(QString file, int i) {
        navigation.button(i)->click();
        QTimer::singleShot(1100, this, [=] {
            grab().save(file);
            qApp->quit();
        });
    }
};
int main(int argc, char **argv) {
    QApplication app(argc, argv);
    app.setStyle("Fusion");
    app.setApplicationName("LIBS-DX Monitor");
    auto args = app.arguments();
    bool test = args.size() == 4 && args[1] == "--snapshot";
    QLockFile lock(QDir::temp().filePath("libs-dx-native-ui.lock"));
    if (!test && !lock.tryLock())
        return 0;
    Desk desk;
    if (test) {
        desk.resize(1336, 758);
        desk.show();
        QTimer::singleShot(2600, &desk, [&] { desk.capture(args[2], args[3].toInt()); });
    } else
        desk.showMaximized();
    return app.exec();
}
