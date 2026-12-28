#include "calibration_dialog.hpp"
#include <QCheckBox>
#include <QComboBox>
#include <QDateTime>
#include <QDoubleSpinBox>
#include <QGridLayout>
#include <QFile>
#include <QJsonDocument>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPointer>
#include <QPushButton>
#include <QTabWidget>
#include <QThread>
#include <QTimer>
#include <QVBoxLayout>
#include <algorithm>
#include <cmath>

namespace libs::ui {
namespace {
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
QDoubleSpinBox* CalibrationDialog::number(QString key,double max,const QString& suffix,int digits) {
    auto* b=new QDoubleSpinBox;b->setDecimals(digits);b->setRange(0,max);
    b->setSingleStep(digits?0.1:1);b->setSuffix(suffix);b->setSpecialValueText("未设");
    b->setMinimumWidth(110);b->setMinimumHeight(34);fields_[key]=b;return b;
}
QComboBox* CalibrationDialog::choice(QString key,const QStringList& labels,const QStringList& values) {
    auto* b=new QComboBox;
    for(int i=0;i<labels.size();++i)b->addItem(labels[i],values.at(i));
    b->setMinimumHeight(34);combos_[key]=b;return b;
}
CalibrationDialog::CalibrationDialog(PipeClient client,QWidget* parent):QDialog(parent),client_(std::move(client)) {
    setWindowTitle("仪器参数 · 巡检标定与联调");resize(1030,620);
    setStyleSheet("QDialog{background:#f5f8fc} QTabWidget::pane{background:white;border:1px solid #d9e3ee;} QTabBar::tab{padding:11px 25px;background:#e8eef6;color:#365070;} QTabBar::tab:selected{background:white;color:#125bc7;font-weight:bold;} QCheckBox{color:#203853} QLineEdit{padding:6px;background:white;border:1px solid #c7d6e7;border-radius:5px;}");
    auto* box=new QVBoxLayout(this);box->setContentsMargins(20,16,20,16);box->setSpacing(12);
    auto* top=new QHBoxLayout;auto* title=new QLabel("巡检前标定");title->setStyleSheet("font-size:21px;font-weight:600;color:#15385d;");
    top->addWidget(title);top->addSpacing(16);live_=hint("正在读取工控机状态…");top->addWidget(live_,1);box->addLayout(top);
    tabs_=new QTabWidget;box->addWidget(tabs_,1);make_motion();make_points();make_signal();
    note_=hint("正在载入工控机配置…");note_->setMinimumHeight(40);box->addWidget(note_);
    auto* footer=new QHBoxLayout;auto_=new QCheckBox("允许开机值守");footer->addWidget(auto_);
    footer->addWidget(hint("保存后保持静止，回到主界面启用自动巡检。"),1);
    auto* close=button("关闭");footer->addWidget(close);save_=button("保存标定参数");footer->addWidget(save_);box->addLayout(footer);
    connect(close,&QPushButton::clicked,this,&QDialog::close);
    connect(save_,&QPushButton::clicked,this,[this]{request("save");});
    connect(this,&QDialog::finished,this,[this]{ticker_->stop();call("calibration",{{"action","unlisten"}},{});});
    tabs_->setEnabled(false);save_->setEnabled(false);
    ticker_=new QTimer(this);connect(ticker_,&QTimer::timeout,this,[this]{read(loaded_?"live":"load");});ticker_->start(750);read("load");
}
void CalibrationDialog::make_motion() {
    auto* pane=new QWidget;auto* v=new QVBoxLayout(pane);v->setContentsMargins(22,18,22,16);v->setSpacing(14);
    v->addWidget(hint("左、右各一个工位。核对左右带号与电机正转方向，再分别记录向右、向左两段时间。"));
    auto* top=new QHBoxLayout;
    top->addWidget(new QLabel("左右位置"));
    auto* orientation=choice("a_side",{"未确认","左 A · 右 B","左 B · 右 A"},{"","left","right"});
    top->addWidget(orientation);
    top->addSpacing(12);top->addWidget(new QLabel("正转方向"));
    top->addWidget(choice("forward_direction",{"未确认","向右","向左"},{"","right","left"}));
    top->addSpacing(20);top->addWidget(new QLabel("标定频率"));top->addWidget(number("jog_hz",50," Hz",1));
    auto* profile=button("读取实际频率");top->addWidget(profile);top->addStretch();v->addLayout(top);
    connect(profile,&QPushButton::clicked,this,[this]{
        call("motor",{{"action","profile"}},[this](const auto& o,bool ok,const auto& msg){
            if (!ok){note_->setText(msg);return;}
            double f=o.value("forward_hz").toDouble();
            if(f<=0 || std::abs(f-o.value("reverse_hz").toDouble())>0.01){note_->setText("请先统一正反向点动频率。");return;}
            fields_["jog_hz"]->setValue(f);note_->setText("已读取频率。若速度或减速参数改变，请重新标定各段时间。");
        });
    });
    auto* g=new QGridLayout;g->setSpacing(10);
    v->addLayout(g);auto* actions=new QHBoxLayout;segment_=new QComboBox;segment_->setMinimumWidth(202);
    for(int i=0;i<pairs.size();++i){
        const auto p=pairs[i];
        auto* caption=new QLabel(route(p));
        g->addWidget(caption,0,2*i);g->addWidget(number(travel(p),50," s",3),0,2*i+1);
        g->setColumnStretch(2*i+1,1);segment_->addItem(route(p),p);
        connect(orientation,&QComboBox::currentIndexChanged,this,[this,caption,i,p](int k){
            const auto label=k==0 ? route(p) : QString((k==1)==(i==0)?"向右 · ":"向左 · ")+route(p);
            caption->setText(label);segment_->setItemText(i,label);
        });
    }
    actions->addWidget(segment_);run_=button("按本段时长试移");actions->addWidget(run_);
    auto* stop=button("停止电机");stop->setObjectName("stopBig");actions->addWidget(stop);
    adopt_=button("采用本次计时");actions->addWidget(adopt_);actions->addStretch();v->addLayout(actions);
    elapsed_=hint("选择行程，填入试移上限（0.100–50.000 秒）。到达标记时可提前停止。计时不含制动滑行。");v->addWidget(elapsed_);v->addStretch();
    connect(run_,&QPushButton::clicked,this,[this]{trial(false);});connect(stop,&QPushButton::clicked,this,[this]{trial(true);});
    connect(adopt_,&QPushButton::clicked,this,[this]{
        const auto j=last_.value("last_jog").toObject();int ms=j.value("elapsed_ms").toInt();
        if(tracked_.isEmpty() || ms<100 || ms>50000 || !last_.value("stopped").toBool())return;
        if(QMessageBox::question(this,"核对测点",route(tracked_)+"：已目视确认停稳位置正确，并采用本次计时？")!=QMessageBox::Yes)return;
        fields_[travel(tracked_)]->setValue(ms/1000.);note_->setText(route(tracked_)+" 已填入计时，请核对后保存。");tracked_.clear();adopt_->setEnabled(false);
    });
    tabs_->addTab(pane,"1   移动时间");
}
void CalibrationDialog::make_points() {
    auto* pane=new QWidget;auto* v=new QVBoxLayout(pane);v->setContentsMargins(20,16,20,16);v->setSpacing(12);
    v->addWidget(hint("确认仪器位于指定测点且下方为空带。取 5 个不同样本的中位数作为本点基准。每点分别设置光学可测窗口。"));
    auto* g=new QGridLayout;g->setSpacing(9);
    QStringList titles={"标定位置","左右位置","到位输入","空带距离","可测下限","可测上限","采样","模型"};
    for(int c=0;c<titles.size();++c)g->addWidget(new QLabel(titles[c]),0,c);
    QStringList pins={"未接"},values={"-1"};for(int j=0;j<16;++j){pins<<"DI"+QString::number(j);values<<QString::number(j);}
    for(int i=0;i<2;++i) {
        int row=i*2+1;auto n=QString::number(i+1);
        g->addWidget(new QLabel(i==0?"A 带位置":"B 带位置"),row,0);
        auto* side=new QLabel("未确认");g->addWidget(side,row,1);
        connect(combos_["a_side"],&QComboBox::currentIndexChanged,this,[i,side](int k){
            side->setText(!k?"未确认":(k==1)==(i==0)?"左侧":"右侧");
        });
        g->addWidget(choice("di_"+n,pins,values),row,2);
        int col=3; for(auto key:{"empty","min","max"})g->addWidget(number(field(key,i),65534," mm"),row,col++);
        sample_[i]=button("取空带值");g->addWidget(sample_[i],row,6);
        connect(sample_[i],&QPushButton::clicked,this,[this,i]{sample(i);});
        g->addWidget(choice("model_"+n,{"沿用","氧化矿","硫化矿"},{"","oxide","sulfide"}),row,7);
        height_[i]=hint("待标定");g->addWidget(height_[i],row+1,1,1,7);
    }
    v->addLayout(g);inverted_=new QCheckBox("到位输入为低电平有效");verify_=new QCheckBox("已逐点核实到位信号与实际测点一致");
    auto* check=new QHBoxLayout;check->addWidget(inverted_);check->addWidget(verify_);check->addStretch();v->addLayout(check);
    for(auto it=combos_.begin();it!=combos_.end();++it)if(it.key().startsWith("di_") || it.key()=="a_side" || it.key()=="forward_direction")
        connect(it.value(),&QComboBox::currentIndexChanged,this,[this]{verify_->setChecked(false);});
    connect(inverted_,&QCheckBox::toggled,this,[this]{verify_->setChecked(false);});
    v->addWidget(hint("A、B 带分别保存空带基准、光谱和预测结果。移动计时不能代替到位反馈，须核对两端 DI 与停稳回读。"));v->addStretch();
    tabs_->addTab(pane,"2   测点与空带");
}
void CalibrationDialog::make_signal() {
    auto* pane=new QWidget;auto* v=new QVBoxLayout(pane);v->setContentsMargins(22,18,22,16);v->setSpacing(14);
    station_=hint("读取站号…");station_->setTextInteractionFlags(Qt::TextSelectableByMouse);v->addWidget(station_);
    auto* g=new QGridLayout;g->setSpacing(12);local_=new QLineEdit;source_=new QLineEdit;
    auto add=[g](int row,int col,const QString& label,QWidget* field){g->addWidget(new QLabel(label),row,col);g->addWidget(field,row,col+1);};
    add(0,0,"工控机本地 IPv4",local_);add(0,2,"来料发送端 IPv4",source_);
    add(1,0,"UDP 端口",number("port",65535,""));add(1,2,"允许报文延迟",number("ttl_ms",60000," ms"));
    add(2,0,"单轮累计采集",number("round_s",86400," s"));add(2,2,"多带轮换间隔",number("dwell_s",86400," s"));v->addLayout(g);
    add(3,0,"正式来料模式",choice("feed_mode",{"开始 / 结束事件","周期快照（兼容）"},{"events","snapshot"}));
    profile_=new QComboBox;
    QFile file("data/feed-preview-profiles.json");
    if(file.open(QIODevice::ReadOnly)) {
        const auto profiles=QJsonDocument::fromJson(file.readAll()).object();
        for(auto name:{"wireless","wired"}) {
            const auto obj=profiles.value(name).toObject();
            if(!obj.value("listen_ipv4").toString().isEmpty() && !obj.value("source_ipv4").toString().isEmpty())
                profile_->addItem(QString(name)=="wireless"?"无线组网 · Tailscale":"网线直连",obj);
        }
    }
    profile_->addItem("使用上方地址",QJsonObject{});
    add(3,2,"联调通道",profile_);
    connect(profile_,&QComboBox::currentIndexChanged,this,[this]{if(last_.value("listening").toBool())request("unlisten");});
    auto* controls=new QHBoxLayout;auto* listen=button("开始监听联调");auto* stop=button("结束监听");controls->addWidget(listen);controls->addWidget(stop);controls->addStretch();v->addLayout(controls);
    connect(listen,&QPushButton::clicked,this,[this]{request("listen");});connect(stop,&QPushButton::clicked,this,[this]{request("unlisten");});
    network_=hint("未监听");network_->setStyleSheet("font-size:16px;font-weight:600;color:#155e74;background:#edf8fb;padding:10px;");v->addWidget(network_);
    v->addWidget(hint("每条带开始、结束各发一次。两次之间保持状态，允许报文延迟不限制来料时长。\n无线或网线预设只用于联调，不改正式地址。预览显示选带和判矿条件，不驱动设备。"));v->addStretch();
    tabs_->addTab(pane,"3   来料信号与计时");
}
void CalibrationDialog::call(const QString& name,QJsonObject args,Reply done) {
    auto client=client_;QPointer<CalibrationDialog> self(this);
    auto* worker=QThread::create([client,name,args,self,done]() mutable {
        QJsonObject data;QString error;bool ok=false;
        try {data=client.command_payload(name,args,12000);ok=true;}catch(const QString& e){error=e;}
        if(self && done)QMetaObject::invokeMethod(self.data(),[self,done,data,ok,error]{if(self)done(data,ok,error);},Qt::QueuedConnection);
    });
    connect(worker,&QThread::finished,worker,&QObject::deleteLater);worker->start();
}
void CalibrationDialog::read(const QString& action) {
    if(reading_)return;
    reading_=true;
    call("calibration",{{"action",action}},[this,action](const auto& data,bool ok,const auto& msg){
        reading_=false;
        if(!ok){last_={};live_->setText("状态未知");note_->setText(msg);run_->setEnabled(false);adopt_->setEnabled(false);collecting_=-1;network_->setText("联调状态未知");return;}
        if(action=="load") {
            load(data.value("config").toObject());loaded_=true;tabs_->setEnabled(true);save_->setEnabled(true);
            station_->setText("站号  "+data.value("station_id").toString()+"    ·    UDP / UTF-8 JSON    ·    使用当前 Unix 毫秒时间戳");
            note_->setText("先完成点位、时间和空带标定，再联调来料。允许分次保存。");
            if (property("previewOnce").toBool()) {
                setProperty("previewOnce",false);
                tabs_->setCurrentIndex(2);
                if (!profile_->currentData().toJsonObject().isEmpty()) request("listen");
            }
        }
        show_live(data);
    });
}
QJsonObject CalibrationDialog::draft() const {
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
void CalibrationDialog::load(const QJsonObject& c) {
    original_=c;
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
    inverted_->setChecked(c.value("di_active_low").toBool());auto_->setChecked(c.value("automatic").toBool(true));
    verify_->setChecked(c.value("layout_version").toInt()==4 && c.value("endpoints_verified").toBool());
}
void CalibrationDialog::show_live(const QJsonObject& d) {
    last_=d;
    const bool off=d.value("laser_off").toBool(), still=d.value("stopped").toBool();
    const int mm=d.value("distance_mm").toInt(-1),word=d.value("input_word").toInt(-1);
    live_->setText(QString("激光 %1  ·  电机 %2  ·  当前距离 %3  ·  输入 %4")
        .arg(off?"已关":"未确认关闭",still?"已停稳":"未停稳",mm>0?QString::number(mm)+" mm":"未知",
        word<0?QString("未知"):QString("0x%1").arg(word,4,16,QChar('0'))));
    const auto j=d.value("last_jog").toObject();
    if(tracking_ && still && j.value("at_ms").toDouble()>previous_jog_) {
        tracking_=false;elapsed_->setText(route(tracked_)+QString("    指令 %1 ms   ·   实际下发至请求停止 %2 ms   ·   停机已回读。请核实位置。")
            .arg(j.value("requested_ms").toInt()).arg(j.value("elapsed_ms").toInt()));
    }
    run_->setEnabled(!pending_ && off && still && collecting_<0);
    adopt_->setEnabled(!tracking_ && !tracked_.isEmpty() && still && !j.isEmpty());
    const auto orientation=combos_["a_side"]->currentData().toString();
    const int mask=d.value("feed_mask").toInt(-1);
    if(!d.value("listening").toBool())network_->setText("未监听 · 仅在联调页启动预览");
    else if(mask<0)network_->setText("正在监听 · 等待来料事件");
    else {
        QStringList bits;
        for(int i=0;i<2;++i)
            bits<<QString(QChar('A'+i))+((mask&(1<<i))?" 有料":" 无料");
        QString text=(d.value("test").toBool()?QString("测试"):QString("现场"))+"   |   "+bits.join("   ·   ")+"   |   "+QDateTime::fromMSecsSinceEpoch(qint64(d.value("sent_ms").toDouble())).toString("HH:mm:ss.zzz");
        if(d.contains("event")) text+=QString("   |   %1 %2 · 第 %3 次\n%4").arg(d.value("belt").toString(),
            d.value("event").toString()=="start"?"开始":"结束").arg(d.value("event_count").toInt()).arg(d.value("decision").toString());
        network_->setText(text);
    }
    for(int i=0;i<2;++i){
        sample_[i]->setEnabled(still && off && !tracking_ && collecting_<0 && mm>0);
        const auto pin=combos_["di_"+QString::number(i+1)]->currentData().toInt();
        const QString pos=word<0 || pin<0?"未核实位置":bool(word&(1<<pin))!=inverted_->isChecked()?"输入有效":"输入未触发";
        const int empty=int(fields_[field("empty",i)]->value()),lo=int(fields_[field("min",i)]->value()),hi=int(fields_[field("max",i)]->value());
        const QString side=orientation.isEmpty()?"左右未确认":((orientation=="left")== (i==0)?"左侧":"右侧");
        QString text=side+QString(i==0?" A 带":" B 带")+"   ·   "+pos;
        if(empty && mm>0) {
            const int h=empty-mm;
            text+=QString("   ·   试算高度 %1 mm   ·   ").arg(h)+(h<20?"料层不足":h>100?"料层过高":"高度符合");
            text+=lo>0 && hi>lo?(mm>=lo && mm<=hi?"   ·   距离可测":"   ·   距离超窗"):"   ·   窗口未设";
        }
        height_[i]->setText(text);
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
void CalibrationDialog::sample(int i){
    if(QMessageBox::question(this,"空带标定",QString("确认仪器已在 %1 带停稳、下方为空带？将采集 5 次新测距。").arg(QChar('A'+i)))!=QMessageBox::Yes)return;
    collecting_=i;samples_.clear();last_counter_=last_.value("sample_counter").toInt(-1);last_stamp_=last_.value("observed_ms").toDouble();
    note_->setText("等待第一条新测距…");
}
void CalibrationDialog::trial(bool stop) {
    QJsonObject req{{"action","stop"}};
    if (!stop) {
        if(pending_ || collecting_>=0)return;
        const auto p=segment_->currentData().toString();const int ms=qRound(fields_[travel(p)]->value()*1000);
        const auto dir=combos_["forward_direction"]->currentData().toString();
        if(ms<100 || dir.isEmpty()){note_->setText("请选择正转方向，填入本段点动时间。最短 0.100 秒。");return;}
        const auto side=combos_["a_side"]->currentData().toString();
        if(side.isEmpty()){note_->setText("请先确认左、右侧对应的带号。");return;}
        const bool right=(p[0]<p[1])==(side=="left");
        if(QMessageBox::question(this,"现场试移",route(p)+QString("，向%1移动，最长 %2 ms。确认当前起点和方向正确？").arg(right?"右":"左").arg(ms),QMessageBox::Yes|QMessageBox::No,QMessageBox::No)!=QMessageBox::Yes)return;
        req["action"]=right==(dir=="right")?"forward":"reverse";req["duration_ms"]=ms;
        previous_jog_=last_.value("last_jog").toObject().value("at_ms").toDouble();tracked_=p;tracking_=true;
        run_->setEnabled(false);adopt_->setEnabled(false);pending_=true;
    }
    call("motor",req,[this,stop](const auto&,bool ok,const auto& msg){
        if(!stop)pending_=false;
        if(!ok){tracking_=false;tracked_.clear();note_->setText(msg);return;}
        note_->setText(stop?"已请求停止，等待电机回读。":"点动已应答，等待停稳后核对测点。");
    });
}
void CalibrationDialog::request(const QString& action) {
    if(collecting_>=0 || pending_){note_->setText("请等待当前标定结束。");return;}
    auto c=draft();save_->setEnabled(false);
    if(action=="listen") {
        const auto profile=profile_->currentData().toJsonObject();
        if(!profile.isEmpty()) {
            c["listen_ipv4"]=profile.value("listen_ipv4");c["source_ipv4"]=profile.value("source_ipv4");
            c["feed_mode"]="events";
        }
    }
    call("calibration",{{"action",action},{"config",c}},[this,action,c](const auto& o,bool ok,const auto& err){
        save_->setEnabled(true);
        if(!ok){note_->setText(err);return;}
        if(action=="save") {
            original_=c;
            auto missing=o.value("missing").toString();note_->setText(missing.isEmpty()?"标定已保存，自动巡检尚未启动。":"已保存，仍需补齐："+missing);
        } else note_->setText(action=="listen"?"仅监听，不启动测量或移位。修改地址或带号后请重新开始监听。":"已结束监听。");
    });
}
} // namespace libs::ui
