#include "calibration_panel.hpp"
#include <QCheckBox>
#include <QComboBox>
#include <QDateTime>
#include <QDoubleSpinBox>
#include <QGridLayout>
#include <QFile>
#include <QJsonDocument>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QWheelEvent>
#include <QThread>
#include <QTimer>
#include <QVBoxLayout>
#include <algorithm>
#include <cmath>

namespace libs::ui {
namespace {
// Scrolling through settings must not accidentally change the selected belt or direction.
template<class T> class ScrollSafe final: public T {
    void wheelEvent(QWheelEvent* e) override { e->ignore(); }
};
QLabel* hint(const QString& s) {
    auto* l=new QLabel(s);l->setWordWrap(true);l->setTextFormat(Qt::PlainText);
    l->setStyleSheet("color:#455e78;font-size:14px;");return l;
}
QPushButton* button(const QString& s) {
    auto* b=new QPushButton(s);b->setObjectName("ghost");b->setMinimumHeight(36);return b;
}
QString travel(QString pair) {return "travel_"+pair+"_ms";}
QString field(const char* part,int i){return QString::fromLatin1(part)+"_"+QString::number(i+1)+"_mm";}
const QStringList pairs={"12","21"};
QString route(const QString& pair){return pair=="12"?"A 带 → B 带":"B 带 → A 带";}
}
QDoubleSpinBox* CalibrationPanel::number(QString key,double max,const QString& suffix,int digits) {
    auto* b=new ScrollSafe<QDoubleSpinBox>;b->setObjectName(key);b->setDecimals(digits);b->setRange(0,max);
    b->setSingleStep(digits?0.1:1);b->setSuffix(suffix);b->setSpecialValueText("未设");
    b->setMinimumWidth(110);b->setMinimumHeight(34);fields_[key]=b;return b;
}
QComboBox* CalibrationPanel::choice(QString key,const QStringList& labels,const QStringList& values) {
    auto* b=new ScrollSafe<QComboBox>;b->setObjectName(key);
    for(int i=0;i<labels.size();++i)b->addItem(labels[i],values.at(i));
    b->setMinimumHeight(34);combos_[key]=b;return b;
}
CalibrationPanel::CalibrationPanel(const PipeClient& client,QWidget* parent):QFrame(parent),client_(client) {
    setObjectName("card");setAccessibleName("双带标定");
    setStyleSheet("QPushButton{padding:5px 12px;} QDoubleSpinBox,QComboBox,QLineEdit{padding:4px 8px;}"
                  "QLabel#step{color:#1558ad;font-weight:600;} QLabel#point{font-weight:600;font-size:15px;}");
    auto* box=new QVBoxLayout(this);box->setContentsMargins(18,12,18,12);box->setSpacing(8);
    auto* top=new QHBoxLayout;auto* title=new QLabel("双带标定");title->setObjectName("cardTitle");
    top->addWidget(title);top->addSpacing(18);live_=hint("正在读取工控机状态…");top->addWidget(live_,1);box->addLayout(top);
    form_=new QWidget;box->addWidget(form_);
    auto* v=new QVBoxLayout(form_);v->setContentsMargins(0,0,0,0);v->setSpacing(8);
    make_motion(v);make_points(v);make_signal(v);
    auto* footer=new QHBoxLayout;auto_=new QCheckBox("允许开机值守");footer->addWidget(auto_);
    note_=hint("正在载入工控机配置…");note_->setMinimumHeight(38);footer->addWidget(note_,1);
    save_=button("保存标定");save_->setObjectName("primary");footer->addWidget(save_);box->addLayout(footer);
    connect(save_,&QPushButton::clicked,this,[this]{save_config();});
    ticker_=new QTimer(this);connect(ticker_,&QTimer::timeout,this,[this]{read(loaded_?"live":"load");});
    refresh_controls();
}
void CalibrationPanel::make_motion(QVBoxLayout* v) {
    auto* top=new QHBoxLayout;
    auto* title=new QLabel("1   确认方向");title->setObjectName("step");top->addWidget(title);
    auto* side=choice("a_side",{"左右未定","左 A · 右 B","左 B · 右 A"},{"","left","right"});
    top->addWidget(side);top->addSpacing(8);
    probe_=button("正转点动 0.3 s");top->addWidget(probe_);
    connect(probe_,&QPushButton::clicked,this,[this]{trial({});});
    top->addWidget(new QLabel("检测头实际移动"));
    auto* direction=choice("forward_direction",{"未确认","向左","向右"},{"","left","right"});
    top->addWidget(direction);top->addStretch();
    top->addWidget(new QLabel("标定频率"));top->addWidget(number("jog_hz",50," Hz",1));
    auto* profile=button("读取频率");top->addWidget(profile);v->addLayout(top);
    connect(profile,&QPushButton::clicked,this,[this]{
        call("motor",{{"action","profile"}},[this](const auto& o,bool ok,const auto& msg){
            if (!ok){note_->setText(msg);return;}
            double f=o.value("forward_hz").toDouble();
            if(f<=0 || std::abs(f-o.value("reverse_hz").toDouble())>0.01){note_->setText("请先统一正反向点动频率。");return;}
            fields_["jog_hz"]->setValue(f);note_->setText("已填入实际频率。调整速度或减速参数后，需重测往返时间。");
        });
    });
    auto* row=new QHBoxLayout;title=new QLabel("2   往返计时");title->setObjectName("step");row->addWidget(title);
    for(int i=0;i<2;++i){
        const auto p=pairs[i];
        auto* time=number(travel(p),50," s",3);time->setAccessibleName(route(p)+"试移上限");
        time->setSpecialValueText("时间上限");row->addWidget(time,1);
        run_[i]=button(route(p));row->addWidget(run_[i],2);
        connect(run_[i],&QPushButton::clicked,this,[this,p]{trial(p);});
        row->addSpacing(12);
    }
    adopt_=button("采用本次计时");row->addWidget(adopt_);v->addLayout(row);
    elapsed_=hint("先看正转时检测头往哪边走，再选实际方向。未看清时保持未确认。");v->addWidget(elapsed_);
    for(auto* field:{side,direction})connect(field,&QComboBox::currentIndexChanged,this,[this]{
        completed_={};tracked_.clear();verify_->setChecked(false);update_routes();refresh_controls();
    });
    connect(adopt_,&QPushButton::clicked,this,[this]{
        const int ms=completed_.value("elapsed_ms").toInt();
        const auto p=tracked_;
        if(p.isEmpty() || ms<100 || ms>50000 || !last_.value("stopped").toBool())return;
        if(QMessageBox::question(this,"核对测点",route(p)+QString("：已目视确认停稳位置正确，并采用 %1 ms？").arg(ms),
                                 QMessageBox::Yes|QMessageBox::No,QMessageBox::No)!=QMessageBox::Yes)return;
        if(p!=tracked_ || !adopt_->isEnabled())return;
        fields_[travel(p)]->setValue(ms/1000.);note_->setText(route(p)+" 已填入计时，请核对后保存。");
        completed_={};tracked_.clear();refresh_controls();
    });
}
QString CalibrationPanel::motion(const QString& pair) const {
    const auto side=combos_["a_side"]->currentData().toString();
    const auto dir=combos_["forward_direction"]->currentData().toString();
    if(side.isEmpty() || dir.isEmpty())return {};
    const bool right=(pair=="12")== (side=="left");
    return right==(dir=="right")?"forward":"reverse";
}
void CalibrationPanel::update_routes(){
    const auto side=combos_["a_side"]->currentData().toString();
    QStringList mapping;
    for(int i=0;i<2;++i){
        const auto p=pairs[i];const bool left=(side=="left")== (i==0);
        const QString pos=side.isEmpty()?"":left?"左侧 · ":"右侧 · ";
        point_[i]->setText(pos+(i==0?"A 带":"B 带"));
        const QString move=side.isEmpty()?"试移":left?"向右试移":"向左试移";
        run_[i]->setText(move+"   "+route(p));
        const auto action=motion(p);
        if(!action.isEmpty())mapping<<route(p)+(action=="forward"?" 用正转":" 用反转");
    }
    elapsed_->setText(mapping.isEmpty()?"面向仪器，按正转时检测头的实际移动方向选择。未看清时保持未确认。":
        mapping.join("   ·   ")+"     |     填入试移上限，到点可提前停止。计时不含制动滑行。");
}
void CalibrationPanel::make_points(QVBoxLayout* v) {
    auto* divider=new QLabel;divider->setObjectName("sectionDivider");v->addWidget(divider);
    auto* g=new QGridLayout;g->setSpacing(7);
    const QStringList titles={"3   空带标定","到位输入","输入状态","空带距离","现场采样","可测下限","可测上限","矿种模型"};
    for(int c=0;c<titles.size();++c){auto* label=new QLabel(titles[c]);if(!c)label->setObjectName("step");g->addWidget(label,0,c);}
    QStringList pins={"未接"},values={"-1"};for(int j=0;j<16;++j){pins<<"DI"+QString::number(j);values<<QString::number(j);}
    for(int i=0;i<2;++i) {
        const int row=i+1;const auto n=QString::number(row);
        point_[i]=new QLabel;point_[i]->setObjectName("point");g->addWidget(point_[i],row,0);
        auto* pin=choice("di_"+n,pins,values);g->addWidget(pin,row,1);
        connect(pin,&QComboBox::currentIndexChanged,this,[this]{verify_->setChecked(false);refresh_controls();});
        height_[i]=hint("未知");height_[i]->setMinimumWidth(90);g->addWidget(height_[i],row,2);
        g->addWidget(number(field("empty",i),65534," mm"),row,3);
        sample_[i]=button(i==0?"取 A 空带值":"取 B 空带值");g->addWidget(sample_[i],row,4);
        connect(sample_[i],&QPushButton::clicked,this,[this,i]{sample(i);});
        g->addWidget(number(field("min",i),65534," mm"),row,5);g->addWidget(number(field("max",i),65534," mm"),row,6);
        g->addWidget(choice("model_"+n,{"沿用","氧化矿","硫化矿"},{"","oxide","sulfide"}),row,7);
    }
    v->addLayout(g);inverted_=new QCheckBox("低电平有效");verify_=new QCheckBox("已核实 A、B 两处到位信号");
    auto* check=new QHBoxLayout;check->addWidget(inverted_);check->addSpacing(14);check->addWidget(verify_);check->addStretch();
    toggle_=button("展开来料与计时设置");toggle_->setCheckable(true);check->addWidget(toggle_);v->addLayout(check);
    connect(inverted_,&QCheckBox::toggled,this,[this]{verify_->setChecked(false);});
    update_routes();
}
void CalibrationPanel::show_feed(){toggle_->setChecked(true);}
int CalibrationPanel::feed_offset() const {return y()+feed_->mapTo(this,QPoint()).y()-8;}
void CalibrationPanel::make_signal(QVBoxLayout* box) {
    feed_=new QWidget;box->addWidget(feed_);feed_->hide();
    connect(toggle_,&QPushButton::toggled,this,[this](bool show){
        toggle_->setText(show?"收起来料与计时设置":"展开来料与计时设置");feed_->setVisible(show);
    });
    auto* v=new QVBoxLayout(feed_);v->setContentsMargins(0,8,0,8);v->setSpacing(8);
    station_=hint("读取站号…");station_->setTextInteractionFlags(Qt::TextSelectableByMouse);v->addWidget(station_);
    auto* g=new QGridLayout;g->setSpacing(12);local_=new QLineEdit;source_=new QLineEdit;
    auto add=[g](int row,int col,const QString& label,QWidget* field){g->addWidget(new QLabel(label),row,col);g->addWidget(field,row,col+1);};
    add(0,0,"工控机本地 IPv4",local_);add(0,2,"来料发送端 IPv4",source_);
    add(1,0,"UDP 端口",number("port",65535,""));add(1,2,"允许报文延迟",number("ttl_ms",60000," ms"));
    add(2,0,"单轮累计采集",number("round_s",86400," s"));add(2,2,"多带轮换间隔",number("dwell_s",86400," s"));v->addLayout(g);
    add(3,0,"正式来料模式",choice("feed_mode",{"开始 / 结束事件","周期快照（兼容）"},{"events","snapshot"}));
    profile_=new ScrollSafe<QComboBox>;profile_->addItem("自定义地址",QJsonObject{});
    QFile file("data/feed-preview-profiles.json");
    if(file.open(QIODevice::ReadOnly)) {
        const auto profiles=QJsonDocument::fromJson(file.readAll()).object();
        for(auto name:{"wireless","wired"}) {
            const auto obj=profiles.value(name).toObject();
            if(!obj.value("listen_ipv4").toString().isEmpty() && !obj.value("source_ipv4").toString().isEmpty())
                profile_->addItem(QString(name)=="wireless"?"无线组网 · Tailscale":"网线直连",obj);
        }
    }
    add(3,2,"地址预设",profile_);
    connect(profile_,&QComboBox::activated,this,[this]{
        const auto p=profile_->currentData().toJsonObject();if(p.isEmpty())return;
        local_->setText(p.value("listen_ipv4").toString());source_->setText(p.value("source_ipv4").toString());
        combos_["feed_mode"]->setCurrentIndex(0);
        note_->setText("已填入地址。点击「保存标定」后切换监听通道。");
    });
    for(auto* edit:{local_,source_})connect(edit,&QLineEdit::textEdited,this,[this]{profile_->setCurrentIndex(0);});
    network_=hint("读取监听状态…");network_->setStyleSheet("font-size:15px;font-weight:600;color:#155e74;background:#edf8fb;padding:8px;");v->addWidget(network_);
    history_=hint("");history_->setTextInteractionFlags(Qt::TextSelectableByMouse);v->addWidget(history_);
    v->addWidget(hint("保存后由工控机常驻监听，关掉界面也能收信号。静止时只显示；启用巡检后需重新发送正式来料。"));
}
void CalibrationPanel::call(const QString& name,QJsonObject args,Reply done) {
    auto client=client_;QPointer<CalibrationPanel> self(this);
    auto* worker=QThread::create([client,name,args,self,done]() mutable {
        QJsonObject data;QString error;bool ok=false;
        try {data=client.command_payload(name,args,12000);ok=true;}catch(const QString& e){error=e;}
        if(self && done)QMetaObject::invokeMethod(self.data(),[self,done,data,ok,error]{if(self)done(data,ok,error);},Qt::QueuedConnection);
    });
    connect(worker,&QThread::finished,worker,&QObject::deleteLater);worker->start();
}
void CalibrationPanel::set_availability(bool manual, bool forward, bool reverse) {
    manual_=manual;forward_=forward;reverse_=reverse;refresh_controls();
}
void CalibrationPanel::refresh_controls(){
    const bool ready=loaded_ && manual_ && !last_.isEmpty() && !last_.value("readonly").toBool() && !saving_;
    const bool idle=ready && !pending_ && !tracking_ && collecting_<0;
    const bool stopped=last_.value("laser_off").toBool() && last_.value("stopped").toBool();
    // Stop is on the fixed parameter toolbar, outside the form disabled during a jog.
    if(!idle && form_->focusWidget() && form_->focusWidget()->hasFocus())form_->focusWidget()->clearFocus();
    form_->setEnabled(idle);auto_->setEnabled(idle);save_->setEnabled(idle);
    const int a=combos_["di_1"]->currentData().toInt(), b=combos_["di_2"]->currentData().toInt();
    verify_->setEnabled(a>=0 && b>=0 && a!=b);
    probe_->setEnabled(idle && stopped && forward_);
    for(int i=0;i<2;++i){
        const auto action=motion(pairs[i]);
        run_[i]->setEnabled(idle && stopped && !action.isEmpty() && (action=="forward"?forward_:reverse_));
        sample_[i]->setEnabled(idle && stopped && last_.value("distance_mm").toInt()>0);
    }
    adopt_->setEnabled(idle && stopped && !tracked_.isEmpty() && !completed_.isEmpty());
}
void CalibrationPanel::showEvent(QShowEvent* e){
    QFrame::showEvent(e);ticker_->start(750);read(loaded_?"live":"load");
}
void CalibrationPanel::hideEvent(QHideEvent* e){
    ++revision_;ticker_->stop();
    last_={};completed_={};tracking_=false;tracked_.clear();
    if(collecting_>=0){collecting_=-1;note_->setText("空带采样已中断，请重新取值。");}
    live_->setText("正在读取工控机状态…");refresh_controls();QFrame::hideEvent(e);
}
void CalibrationPanel::read(const QString& action) {
    if(reading_ || pending_ || saving_)return;
    reading_=true;
    const auto revision=revision_;
    call("calibration",{{"action",action}},[this,action,revision](const auto& data,bool ok,const auto& msg){
        reading_=false;
        if(!isVisible() || revision!=revision_)return;
        if(!ok){
            last_={};live_->setText("状态未知");note_->setText(msg);tracking_=false;completed_={};tracked_.clear();
            collecting_=-1;network_->setText("监听状态未知");history_->clear();
            for(auto* label:height_){label->setText("未知");label->setToolTip({});}
            refresh_controls();return;
        }
        if(loaded_ && last_.isEmpty())note_->setText("已恢复读取，核对标定后保存。");
        if(action=="load") {
            load(data.value("config").toObject());loaded_=true;
            station_->setText("站号  "+data.value("station_id").toString()+"    ·    UDP / UTF-8 JSON    ·    使用当前 Unix 毫秒时间戳");
            note_->setText("可以分次保存。保存后保持静止，自动巡检在主界面启用。");
        }
        show_live(data);refresh_controls();
    });
}
QJsonObject CalibrationPanel::draft() const {
    QJsonObject c;c["layout_version"]=4;
    for(auto it=fields_.cbegin();it!=fields_.cend();++it){
        auto* f=it.value();f->interpretText();const double mult=it.key().startsWith("travel_")?1000:1;
        c[it.key()]=f->value()>0?QJsonValue(std::round(f->value()*mult*10)/10):QJsonValue(QJsonValue::Null);
    }
    for(auto it=combos_.cbegin();it!=combos_.cend();++it){const auto data=it.value()->currentData();
        c[it.key()]=it.key().startsWith("di_")?QJsonValue(data.toInt()):QJsonValue(data.toString());}
    c["automatic"]=auto_->isChecked();c["listen_ipv4"]=local_->text().trimmed();c["source_ipv4"]=source_->text().trimmed();
    c["endpoints_verified"]=verify_->isChecked();c["di_active_low"]=inverted_->isChecked();return c;
}
void CalibrationPanel::load(const QJsonObject& c) {
    for(auto it=fields_.begin();it!=fields_.end();++it)it.value()->setValue(c.value(it.key()).toDouble()/(it.key().startsWith("travel_")?1000:1));
    for(auto it=combos_.begin();it!=combos_.end();++it)it.value()->setCurrentIndex(std::max(0,it.value()->findData(c.value(it.key()).toVariant().toString())));
    if (!c.contains("a_side") && c.value("layout_version").toInt()==0)
        combos_["a_side"]->setCurrentIndex(1); // 只在空白表单建议左 A 右 B，不写现场配置。
    if (!c.contains("feed_mode") && !c.value("listen_ipv4").toString().isEmpty()) combos_["feed_mode"]->setCurrentIndex(1);
    if(c.value("layout_version").toInt()!=4){
        for(int i:{0,1}) {
            fields_[field("empty",i)]->setValue(c.value(i?"empty_b_mm":"empty_a_mm").toDouble());
            for(auto key:{"min","max"})fields_[field(key,i)]->setValue(c.value("valid_"+QString(key)+"_mm").toDouble());
        }
    }
    for(const auto& [k,val]:QMap<QString,int>{{"port",45130},{"ttl_ms",5000},{"round_s",900},{"dwell_s",1800}}.asKeyValueRange())
        if(!fields_[k]->value())fields_[k]->setValue(val);
    local_->setText(c.value("listen_ipv4").toString());source_->setText(c.value("source_ipv4").toString());
    profile_->setCurrentIndex(0);
    for(int i=1;i<profile_->count();++i){
        const auto preset=profile_->itemData(i).toJsonObject();
        if(local_->text()==preset.value("listen_ipv4").toString() && source_->text()==preset.value("source_ipv4").toString())
            profile_->setCurrentIndex(i);
    }
    inverted_->setChecked(c.value("di_active_low").toBool());auto_->setChecked(c.value("automatic").toBool(true));
    verify_->setChecked(c.value("layout_version").toInt()==4 && c.value("endpoints_verified").toBool());
}
void CalibrationPanel::show_live(const QJsonObject& d) {
    last_=d;
    const bool off=d.value("laser_off").toBool(), still=d.value("stopped").toBool();
    const int mm=d.value("distance_mm").toInt(-1),word=d.value("input_word").toInt(-1);
    const auto active=[this,word](int pin){
        return word>=0 && pin>=0 && (bool(word&(1<<pin))!=inverted_->isChecked());
    };
    const int a=combos_["di_1"]->currentData().toInt(), b=combos_["di_2"]->currentData().toInt();
    QString position="未确认";
    if(still && verify_->isChecked() && a>=0 && b>=0 && a!=b && active(a)!=active(b))
        position=active(a)?"A 带":"B 带";
    live_->setText(QString("当前工位 %1  ·  激光 %2  ·  电机 %3  ·  当前距离 %4  ·  输入 %5")
        .arg(position,off?"已关":"未确认关闭",still?"已停稳":"未确认停稳",mm>0?QString::number(mm)+" mm":"未知",
        word<0?QString("未知"):QString("0x%1").arg(word,4,16,QChar('0'))));
    const auto j=d.value("last_jog").toObject();
    if(!completed_.isEmpty() && (!still || j!=completed_)){
        completed_={};tracked_.clear();update_routes();
    }
    if(tracking_ && !pending_ && still){
        tracking_=false;
        const bool matched=j.value("at_ms").toDouble()>previous_jog_ && j.value("direction").toString()==requested_action_
            && j.value("requested_ms").toInt()==requested_ms_ && j.value("elapsed_ms").toInt()>0;
        if(!matched){
            tracked_.clear();note_->setText("未取得本次有效点动回读，不能采用计时。请核对电机状态。");
        } else if(tracked_.isEmpty()) {
            note_->setText("已停稳。按刚才看到的检测头移动方向选择向左或向右，再保存标定。");
        } else {
            completed_=j;
            elapsed_->setText(route(tracked_)+QString("    指令 %1 ms   ·   发出停止请求前 %2 ms   ·   计时不含制动滑行。")
                .arg(j.value("requested_ms").toInt()).arg(j.value("elapsed_ms").toInt()));
            note_->setText("停机已回读。核对实际停稳位置后，点击「采用本次计时」。");
        }
    }
    const int mask=d.value("feed_mask").toInt(-1);
    QString state;
    if(!d.value("configured").toBool())state="未设置监听地址 · 选择地址预设后保存标定";
    else if(!d.value("listening").toBool())state=QString("监听失败（%1），正在重试 · 核对本机 IP 和端口占用").arg(d.value("socket_error").toInt());
    else {
        state=QString("UDP %1 监听中  ·  ").arg(d.value("port").toInt())+(d.value("preview").toBool()?"仅预览":"自动巡检");
        if(mask<0)state+="  ·  等待来料信号";
        else {
            state+=d.value("test").toBool()?"  ·  测试":"  ·  现场";
            state+=QString("  ·  A 带 %1  ·  B 带 %2").arg(mask&1?"有料":"无料",mask&2?"有料":"无料");
            if(d.contains("decision"))state+="\n"+d.value("decision").toString();
        }
    }
    network_->setText(state);
    const auto history=d.value("history").toArray();QStringList rows;
    for(int i=int(history.size())-1;i>=0;--i){
        const auto row=history.at(i).toObject();
        rows<<QString("%1     第 %2 条     %3     %4 带%5     %6").arg(
            QDateTime::fromMSecsSinceEpoch(qint64(row.value("received_ms").toDouble())).toString("HH:mm:ss.zzz"),
            QString::number(row.value("count").toInt()),row.value("test").toBool()?"测试":"现场",row.value("belt").toString(),
            row.value("ack").toString()=="start"?"开始":"结束",row.value("ack_sent").toBool()?"已发回执":"回执发送失败");
    }
    history_->setText(rows.isEmpty()?"暂无收发记录":rows.join("\n"));
    if(d.value("readonly").toBool()){
        live_->setText("自动巡检中 · 来料记录只读，停止巡检后可标定");
        collecting_=-1;tracking_=false;completed_={};tracked_.clear();
    }
    for(int i=0;i<2;++i){
        const auto pin=combos_["di_"+QString::number(i+1)]->currentData().toInt();
        const bool known=word>=0 && pin>=0;
        height_[i]->setText(!known?"未知":active(pin)?"已触发":"未触发");
        const int empty=int(fields_[field("empty",i)]->value()),lo=int(fields_[field("min",i)]->value()),hi=int(fields_[field("max",i)]->value());
        QString info;
        if(empty && mm>0){
            const int h=empty-mm;
            info=QString("试算高度 %1 mm · ").arg(h)+(h<20?"料层不足":h>100?"料层过高":"高度符合");
            info+=lo>0 && hi>lo?(mm>=lo && mm<=hi?" · 距离可测":" · 距离超窗"):" · 窗口未设";
        }
        height_[i]->setToolTip(info);
    }
    if(collecting_<0)return;
    if(!still || !off || mm<=0 || !d.value("sample_counter").isDouble()){
        collecting_=-1;note_->setText("标定中断：请核实测距、激光关闭和电机停稳状态。");return;
    }
    const auto count=d.value("sample_counter").toInt();const double t=d.value("observed_ms").toDouble();
    if(t<=last_stamp_ || count==last_counter_)return;
    last_stamp_=t;last_counter_=count;samples_<<mm;
    note_->setText(QString("%1 带空带采样  %2 / 5").arg(QChar('A'+collecting_)).arg(samples_.size()));
    if(samples_.size()==5){
        std::sort(samples_.begin(),samples_.end());fields_[field("empty",collecting_)]->setValue(samples_[2]);
        note_->setText(QString("%1 带空带中位数 %2 mm，范围 %3–%4 mm。已填入表单，核对后保存。").arg(QChar('A'+collecting_)).arg(samples_[2]).arg(samples_.first()).arg(samples_.last()));
        collecting_=-1;
    }
}
void CalibrationPanel::sample(int i){
    if(QMessageBox::question(this,"空带标定",QString("确认仪器已在 %1 带停稳、下方为空带？将采集 5 次新测距。").arg(QChar('A'+i)))!=QMessageBox::Yes)return;
    if(!sample_[i]->isEnabled())return;
    ++revision_;collecting_=i;refresh_controls();samples_.clear();last_counter_=last_.value("sample_counter").toInt(-1);last_stamp_=last_.value("observed_ms").toDouble();
    note_->setText("等待第一条新测距…");
}
void CalibrationPanel::stop_motor(){
    call("motor",{{"action","stop"}},[this](const auto&,bool ok,const auto& msg){
        note_->setText(ok?"已请求停止，等待电机回读。":msg);
    });
}
void CalibrationPanel::trial(const QString& pair) {
    const bool probe=pair.isEmpty();
    auto* trigger=probe?probe_:run_[pair=="12"?0:1];
    if(!trigger->isEnabled())return;
    const auto action=probe?QString("forward"):motion(pair);
    const int ms=probe?300:qRound(fields_[travel(pair)]->value()*1000);
    if(ms<100){note_->setText("先填写该行程的试移时间上限，范围 0.100–50.000 秒。");return;}
    const auto message=probe?QString("正转点动 0.3 秒，观察检测头向左还是向右。\n确认两侧都有移动余量、行程内无人且可随时停止？"):
        trigger->text()+QString("，最长 %1 ms。确认检测头在起点，方向正确且行程内无人？").arg(ms);
    if(QMessageBox::question(this,"现场试移",message,QMessageBox::Yes|QMessageBox::No,QMessageBox::No)!=QMessageBox::Yes || !trigger->isEnabled())return;
    ++revision_;previous_jog_=last_.value("last_jog").toObject().value("at_ms").toDouble();completed_={};
    tracked_=pair;requested_action_=action;requested_ms_=ms;pending_=true;tracking_=true;refresh_controls();
    call("motor",{{"action",action},{"duration_ms",ms}},[this](const auto&,bool ok,const auto& msg){
        pending_=false;
        if(!ok){tracking_=false;tracked_.clear();note_->setText(msg);}
        else note_->setText("点动已应答，等待停稳回读。");
        refresh_controls();
    });
}
void CalibrationPanel::save_config() {
    if(collecting_>=0 || pending_ || tracking_ || saving_ || !manual_){note_->setText("请等待当前标定结束。");return;}
    ++revision_;auto c=draft();saving_=true;refresh_controls();
    call("calibration",{{"action","save"},{"config",c}},[this](const auto& o,bool ok,const auto& err){
        saving_=false;refresh_controls();
        if(!ok){note_->setText(err);return;}
        show_live(o);refresh_controls();
        const auto missing=o.value("missing").toString();
        note_->setText(missing.isEmpty()?"标定已保存，自动巡检尚未启动。":"已保存，仍需补齐："+missing);
    });
}
} // namespace libs::ui
