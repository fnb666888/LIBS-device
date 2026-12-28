#include <QApplication>
#include <QMessageBox>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QCheckBox>
#include <QPushButton>
#include <QTimer>
#include <QElapsedTimer>
#include <QThread>
#include <cstdio>
#include <cstdlib>
#include <mutex>
#include "calibration_panel.hpp"
using namespace libs::ui;
namespace {
std::mutex lock;
QJsonObject last, saved;
int n=0, calls=0;
#define CHECK(expr) do{if(!(expr)){fprintf(stderr,"test failed %d: %s\n",__LINE__,#expr);std::exit(1);}}while(false)
void waitFor(std::function<bool()> predicate) {
    QElapsedTimer t;t.start();
    while(!predicate() && t.elapsed()<6500){QApplication::processEvents();QThread::msleep(6);}
    CHECK(predicate());
}
void accept(QPushButton* button) {
    CHECK(button && button->isEnabled());
    QTimer::singleShot(25,[]{auto* box=qobject_cast<QMessageBox*>(QApplication::activeModalWidget());CHECK(box);box->button(QMessageBox::Yes)->click();});
    button->click();
}
}
// Link only the instrument panel with a deterministic in-process stand-in, without pipe_client.cpp.
QJsonObject PipeClient::command_payload(const QString& command,const QJsonObject& args,int){
    std::lock_guard<std::mutex> guard(lock);
    const auto act=args["action"].toString();
    if(command=="motor"){
        ++calls;
        last={{"direction",act},{"requested_ms",args["duration_ms"]},{"elapsed_ms",args["duration_ms"].toInt()-10},{"at_ms",calls}};return {};
    }
    CHECK(command=="calibration");
    if(act=="save") saved=args["config"].toObject();
    ++n;
    return {{"laser_off",true},{"stopped",true},{"input_word",1},{"distance_mm",510+n%5},{"sample_counter",n},{"observed_ms",n*100},{"config",saved},{"last_jog",last}};
}
int main(int argc,char**argv){
    QApplication app(argc,argv);CalibrationPanel panel(PipeClient("simulation"),nullptr);panel.setAttribute(Qt::WA_DontShowOnScreen);panel.show();panel.set_availability(true,true,true);
    auto button=[&](const QString& s)->QPushButton*{for(auto* b:panel.findChildren<QPushButton*>())if(b->text().contains(s))return b;return nullptr;};
    auto combo=[&](const QString& s){return panel.findChild<QComboBox*>(s);};
    auto number=[&](const QString& s){return panel.findChild<QDoubleSpinBox*>(s);};
    auto* a=combo("a_side");auto* dir=combo("forward_direction");auto* probe=button("正转点动");auto* adopt=button("采用");auto* save=button("保存标定");
    auto* ab=button("A 带 → B 带");auto* ba=button("B 带 → A 带");
    waitFor([&]{return probe->isEnabled();});CHECK(a->currentData()=="left" && dir->currentData()=="" && !ab->isEnabled() && !ba->isEnabled());
    accept(probe);waitFor([&]{return probe->isEnabled();});CHECK(!adopt->isEnabled() && !ab->isEnabled() && !ba->isEnabled());
    number("travel_12_ms")->setValue(1.75);number("travel_21_ms")->setValue(2.25);
    for(auto side:{"left","right"})for(auto direction:{"left","right"}){
        a->setCurrentIndex(a->findData(side));dir->setCurrentIndex(dir->findData(direction));
        CHECK(!adopt->isEnabled());
        for(auto* b:{ab,ba}){
            const bool right=(b==ab)==(QString(side)=="left");
            CHECK(b->text().contains(right?"向右":"向左"));
            accept(b);waitFor([&]{return adopt->isEnabled();});
            {std::lock_guard<std::mutex> guard(lock);CHECK(last["direction"].toString()==(right==(QString(direction)=="right")?"forward":"reverse"));CHECK(last["requested_ms"].toInt()==(b==ab?1750:2250));}
        }
    }
    accept(adopt);CHECK(number("travel_21_ms")->value()==2.24 && number("travel_12_ms")->value()==1.75);
    panel.set_availability(true,false,true);CHECK(!probe->isEnabled() && !ba->isEnabled() && ab->isEnabled());
    panel.set_availability(false,false,false);CHECK(!save->isEnabled() && !ab->isEnabled());panel.set_availability(true,true,true);
    accept(button("取 A 空带值"));waitFor([&]{return save->isEnabled();});CHECK(number("empty_1_mm")->value()==512 && number("empty_2_mm")->value()==0);
    save->click();waitFor([&]{return save->isEnabled();});
    {std::lock_guard<std::mutex> guard(lock);CHECK(calls==9 && saved["a_side"]=="right" && saved["forward_direction"]=="right" && saved["travel_21_ms"].toInt()==2240 && saved["empty_1_mm"].toInt()==512 && saved["empty_2_mm"].isNull());}
    puts("OK: direction probe, 8 routes, timing adoption, directional limit, inspection lock, 5-sample median and save");
}
