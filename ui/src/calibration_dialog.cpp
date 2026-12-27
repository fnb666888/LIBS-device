#include "calibration_dialog.hpp"
#include <QCheckBox>
#include <QComboBox>
#include <QDateTime>
#include <QDoubleSpinBox>
#include <QGridLayout>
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
const QStringList pairs={"12","21","23","32","13","31"};
QString route(const QString& pair){return "P"+pair.left(1)+" → P"+pair.right(1);}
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
    v->addWidget(hint("按从左到右定义 P1、P2、P3。先在电机卡片确认正反向和频率，再分别标定每一段。跨点直达请单独测量。"));
    auto* top=new QHBoxLayout;top->addWidget(new QLabel("正转方向"));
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
    for(int i=0;i<pairs.size();++i){const auto& p=pairs[i];int col=(i%2)*2;
        g->addWidget(new QLabel(route(p)),i/2,col);g->addWidget(number(travel(p),50," s",3),i/2,col+1);g->setColumnStretch(col+1,1);
    }
    v->addLayout(g);auto* actions=new QHBoxLayout;segment_=new QComboBox;
    for(const auto& p:pairs)segment_->addItem(route(p),p);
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
    QStringList titles={"位置","对应带","到位输入","空带距离","可测下限","可测上限","采样","模型"};
    for(int c=0;c<titles.size();++c)g->addWidget(new QLabel(titles[c]),0,c);
    QStringList pins={"未接"},values={"-1"};for(int j=0;j<16;++j){pins<<"DI"+QString::number(j);values<<QString::number(j);}
    for(int i=0;i<3;++i) {
        int row=i*2+1;auto n=QString::number(i+1);
        g->addWidget(new QLabel(QStringList{"P1 左","P2 中","P3 右"}[i]),row,0);
        g->addWidget(choice("role_"+n,{"备用","A 带","B 带","C 带"},{"","A","B","C"}),row,1);
        g->addWidget(choice("di_"+n,pins,values),row,2);
        int col=3; for(auto key:{"empty","min","max"})g->addWidget(number(field(key,i),65534," mm"),row,col++);
        sample_[i]=button("取空带值");g->addWidget(sample_[i],row,6);
        connect(sample_[i],&QPushButton::clicked,this,[this,i]{sample(i);});
        g->addWidget(choice("model_"+n,{"沿用","氧化矿","硫化矿"},{"","oxide","sulfide"}),row,7);
        height_[i]=hint("待标定");g->addWidget(height_[i],row+1,1,1,7);
    }
    v->addLayout(g);inverted_=new QCheckBox("到位输入为低电平有效");verify_=new QCheckBox("已逐点核实到位信号与实际测点一致");
    auto* check=new QHBoxLayout;check->addWidget(inverted_);check->addWidget(verify_);check->addStretch();v->addLayout(check);
    for(auto it=combos_.begin();it!=combos_.end();++it)if(it.key().startsWith("di_") || it.key().startsWith("role_") || it.key()=="forward_direction")
        connect(it.value(),&QComboBox::currentIndexChanged,this,[this]{verify_->setChecked(false);});
    connect(inverted_,&QCheckBox::toggled,this,[this]{verify_->setChecked(false);});
    v->addWidget(hint("仅接 A、B 时可把另一点设为备用。点动时间只用于控制行程；自动检测还须收到唯一的到位输入和停机回读。"));v->addStretch();
    tabs_->addTab(pane,"2   测点与空带");
}
void CalibrationDialog::make_signal() {
    auto* pane=new QWidget;auto* v=new QVBoxLayout(pane);v->setContentsMargins(22,18,22,16);v->setSpacing(14);
    station_=hint("读取站号…");station_->setTextInteractionFlags(Qt::TextSelectableByMouse);v->addWidget(station_);
    auto* g=new QGridLayout;g->setSpacing(12);local_=new QLineEdit;source_=new QLineEdit;
    auto add=[g](int row,int col,const QString& label,QWidget* field){g->addWidget(new QLabel(label),row,col);g->addWidget(field,row,col+1);};
    add(0,0,"工控机本地 IPv4",local_);add(0,2,"来料发送端 IPv4",source_);
    add(1,0,"UDP 端口",number("port",65535,""));add(1,2,"信号有效期",number("ttl_ms",60000," ms"));
    add(2,0,"单轮累计采集",number("round_s",86400," s"));add(2,2,"多带轮换间隔",number("dwell_s",86400," s"));v->addLayout(g);
    auto* controls=new QHBoxLayout;auto* listen=button("开始监听联调");auto* stop=button("结束监听");controls->addWidget(listen);controls->addWidget(stop);controls->addStretch();v->addLayout(controls);
    connect(listen,&QPushButton::clicked,this,[this]{request("listen");});connect(stop,&QPushButton::clicked,this,[this]{request("unlisten");});
    network_=hint("未监听");network_->setStyleSheet("font-size:16px;font-weight:600;color:#155e74;background:#edf8fb;padding:10px;");v->addWidget(network_);
    v->addWidget(hint("每秒发一条完整状态，A / B / C 使用 true 或 false。仅两带可省略 C。联调加 test: true，只看信号，不调度设备。\n网络来料表示选带，测距确认有矿还须满足：空带距离 − 实测距离在 20–100 mm 内，且实测距离在本点窗口内。"));v->addStretch();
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
        }
        show_live(data);
    });
}
QJsonObject CalibrationDialog::draft() const {
    auto c=original_;c["layout_version"]=3;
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
    if(c.value("layout_version").toInt()!=3){
        combos_["role_1"]->setCurrentIndex(1);combos_["role_3"]->setCurrentIndex(2);
        for(int i:{0,2}) {
            fields_[field("empty",i)]->setValue(c.value(i?"empty_b_mm":"empty_a_mm").toDouble());
            for(auto key:{"min","max"})fields_[field(key,i)]->setValue(c.value("valid_"+QString(key)+"_mm").toDouble());
        }
    }
    for(const auto& [k,val]:QMap<QString,int>{{"port",45130},{"ttl_ms",5000},{"round_s",900},{"dwell_s",1800}}.asKeyValueRange())
        if(!fields_[k]->value())fields_[k]->setValue(val);
    local_->setText(c.value("listen_ipv4").toString());source_->setText(c.value("source_ipv4").toString());
    inverted_->setChecked(c.value("di_active_low").toBool());auto_->setChecked(c.value("automatic").toBool(true));
    verify_->setChecked(c.value("layout_version").toInt()==3 && c.value("endpoints_verified").toBool());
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
    const int mask=d.value("feed_mask").toInt(-1);
    if(!d.value("listening").toBool())network_->setText("未监听 · 仅在联调页启动预览");
    else if(mask<0)network_->setText("正在监听 · 未收到有效状态或报文已过期");
    else {
        QStringList bits;
        for(int i=0;i<3;++i)if(i!=2 || combos_["role_1"]->currentData()=="C" || combos_["role_2"]->currentData()=="C" || combos_["role_3"]->currentData()=="C")
            bits<<QString(QChar('A'+i))+((mask&(1<<i))?" 有料":" 无料");
        network_->setText((d.value("test").toBool()?QString("测试报文"):QString("现场报文"))+"   |   "+bits.join("   ·   ")+"   |   "+QDateTime::fromMSecsSinceEpoch(qint64(d.value("sent_ms").toDouble())).toString("HH:mm:ss.zzz"));
    }
    for(int i=0;i<3;++i){
        sample_[i]->setEnabled(still && off && !tracking_ && collecting_<0 && mm>0);
        const auto pin=combos_["di_"+QString::number(i+1)]->currentData().toInt();
        const QString pos=word<0 || pin<0?"未核实位置":bool(word&(1<<pin))!=inverted_->isChecked()?"输入有效":"输入未触发";
        const int empty=int(fields_[field("empty",i)]->value()),lo=int(fields_[field("min",i)]->value()),hi=int(fields_[field("max",i)]->value());
        QString text=pos;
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
    note_->setText(QString("P%1 空带采样  %2 / 5").arg(collecting_+1).arg(samples_.size()));
    if(samples_.size()==5){
        std::sort(samples_.begin(),samples_.end());fields_[field("empty",collecting_)]->setValue(samples_[2]);
        note_->setText(QString("P%1 空带中位数 %2 mm，范围 %3–%4 mm。已填入表单，核对后保存。").arg(collecting_+1).arg(samples_[2]).arg(samples_.first()).arg(samples_.last()));
        collecting_=-1;
    }
}
void CalibrationDialog::sample(int i){
    if(QMessageBox::question(this,"空带标定",QString("确认仪器已在 P%1 停稳、下方为空带？将采集 5 次新测距。").arg(i+1))!=QMessageBox::Yes)return;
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
        const bool right=p[0]<p[1];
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
