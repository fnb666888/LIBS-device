#pragma once
#include <QDialog>
#include <QHash>
#include <QJsonObject>
#include <QVector>
#include "pipe_client.hpp"
class QLabel;
class QPushButton;
class QComboBox;
class QDoubleSpinBox;
class QCheckBox;
class QLineEdit;
class QTabWidget;
class QTimer;

namespace libs::ui {
class CalibrationDialog final : public QDialog {
public:
    CalibrationDialog(PipeClient client, QWidget* parent);
private:
    using Reply=std::function<void(const QJsonObject&,bool,const QString&)>;
    void call(const QString&,QJsonObject,Reply);
    void read(const QString& action);
    void show_live(const QJsonObject& data);
    QJsonObject draft() const;
    void load(const QJsonObject&);
    void sample(int index);
    void trial(bool stop);
    void request(const QString& action);
    void make_motion();
    void make_points();
    void make_signal();
    QDoubleSpinBox* number(QString key, double max, const QString& suffix, int digits=0);
    QComboBox* choice(QString key, const QStringList& labels, const QStringList& values);
    PipeClient client_;
    QTabWidget* tabs_{};
    QLabel *live_{}, *note_{}, *network_{}, *station_{}, *elapsed_{}, *height_[2]{};
    QPushButton *save_{}, *run_{}, *adopt_{}, *sample_[2]{};
    QComboBox *segment_{}, *profile_{};
    QCheckBox *verify_{}, *inverted_{}, *auto_{};
    QLineEdit *local_{}, *source_{};
    QTimer* ticker_{};
    QHash<QString,QDoubleSpinBox*> fields_;
    QHash<QString,QComboBox*> combos_;
    QJsonObject original_, last_;
    bool reading_=false, loaded_=false, pending_=false, tracking_=false;
    int collecting_=-1, last_counter_=-1;
    double last_stamp_=0, previous_jog_=0;
    QString tracked_;
    QVector<int> samples_;
};
} // namespace libs::ui
