// Reimei's window frame.
// Looks: soft corners, a centred title, round buttons in the colours of daybreak.
// Behaves like Windows: minimise, maximise, close, in that order, at the top right,
// with the corner itself belonging to Close when the window fills the screen.
#pragma once

#include <KDecoration3/DecoratedWindow>
#include <KDecoration3/Decoration>
#include <KDecoration3/DecorationButton>
#include <KDecoration3/DecorationButtonGroup>
#include <KDecoration3/DecorationSettings>
#include <KDecoration3/DecorationShadow>

#include <QVariant>

class QVariantAnimation;

namespace Reimei
{

class Frame : public KDecoration3::Decoration
{
    Q_OBJECT

public:
    explicit Frame(QObject *parent = nullptr, const QVariantList &args = QVariantList());

    bool init() override;
    void paint(QPainter *painter, const QRectF &repaintArea) override;

    bool isActive() const;
    // whether the window touches these sides of the screen (snapped or filling it)
    bool touches(Qt::Edges edges) const;
    qreal titleHeight() const;
    bool buttonsHovered() const;
    void buttonHoverChanged();
    // in a moment, when the button groups have taken a change in as well
    void layoutLater();

private:
    void layoutFrame();
    void layoutButtons();
    void updateShadow();
    bool isMaximized() const;
    bool isSnapped() const;
    bool hasBar() const;
    qreal radius() const;

    KDecoration3::DecorationButtonGroup *m_left = nullptr;
    KDecoration3::DecorationButtonGroup *m_right = nullptr;
};

class Button : public KDecoration3::DecorationButton
{
    Q_OBJECT

public:
    Button(KDecoration3::DecorationButtonType type, KDecoration3::Decoration *decoration, QObject *parent);
    // A button by itself, for KDE's GTK settings: they take a picture of each one for
    // the programs that draw their own title bar. args: the type, the decoration
    explicit Button(QObject *parent, const QVariantList &args);
    static KDecoration3::DecorationButton *create(KDecoration3::DecorationButtonType type, KDecoration3::Decoration *decoration, QObject *parent);

    void paint(QPainter *painter, const QRectF &repaintArea) override;

    // empty room at the outer side that still counts as the button
    void setOuterRoom(qreal left, qreal right);

private:
    void paintBead(QPainter *painter, const QRectF &bead) const;
    void paintSign(QPainter *painter, const QRectF &bead) const;
    QColor beadColor() const;

    bool isAwake() const;

    Frame *m_frame;
    QVariantAnimation *m_hover;
    bool m_alone = false;
    qreal m_roomLeft = 0;
    qreal m_roomRight = 0;
};

}
