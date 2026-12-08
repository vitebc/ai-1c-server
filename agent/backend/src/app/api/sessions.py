"""GET /sessions и GET /sessions/{id}/messages — просмотр диалогов.

Без авторизации (закрытый контур, как остальной API бэкенда). Ответы агента
хранятся в tables `sessions`/`messages` (см. app/db/models.py) — здесь только
чтение: история для отладки и аудита, источник — те же записи, что питает
контекст чата.

GET /stats/requests уже отдаёт вопрос+ответ одного обращения; эти эндпоинты
дают весь диалог сессии целиком (все раунды user/assistant).
"""

from __future__ import annotations

from datetime import datetime

from fastapi import APIRouter, HTTPException, Query
from sqlalchemy import desc, func, select

from app.db.models import AgentRound, ChatSession, Message, User
from app.db.session import SessionFactory

router = APIRouter(tags=["sessions"])


def _strip_tz(dt: datetime | None) -> datetime | None:
    """Колонка TIMESTAMP WITHOUT TIME ZONE — снимаем tzinfo (как в stats.py)."""
    if dt is not None and dt.tzinfo is not None:
        return dt.replace(tzinfo=None)
    return dt


@router.get("/sessions")
async def list_sessions(
    user_id: str | None = Query(default=None, max_length=128),
    base_name: str | None = Query(default=None, max_length=128),
    agent: str | None = Query(default=None, max_length=64),
    from_: datetime | None = Query(default=None, alias="from"),
    to: datetime | None = Query(default=None),
    limit: int = Query(default=50, ge=1, le=500),
    offset: int = Query(default=0, ge=0),
) -> dict:
    """Список диалогов с фильтрами и пагинацией (новые сверху).

    user_id — onec_id пользователя 1С (таблица users); agent — имя рантайм-агента.
    from/to — по дате создания сессии.
    """
    from_ = _strip_tz(from_)
    to = _strip_tz(to)

    async with SessionFactory() as s:
        # Подзапрос для подсчёта сообщений по ролям
        msg_stats_sq = (
            select(
                Message.session_id.label("session_id"),
                func.count().filter(Message.role == "user").label("user_count"),
                func.count().filter(Message.role == "assistant").label("assistant_count"),
            )
            .group_by(Message.session_id)
            .subquery()
        )

        # Подзапрос для подсчёта вызовов инструментов
        tool_stats_sq = (
            select(
                AgentRound.session_id.label("session_id"),
                func.count().label("tool_calls_count"),
            )
            .where(AgentRound.role == "tool")
            .group_by(AgentRound.session_id)
            .subquery()
        )

        q = (
            select(
                ChatSession,
                User.onec_id,
                User.display_name,
                func.count(Message.id),
                func.max(Message.created_at),
                func.coalesce(msg_stats_sq.c.user_count, 0),
                func.coalesce(msg_stats_sq.c.assistant_count, 0),
                func.coalesce(tool_stats_sq.c.tool_calls_count, 0),
            )
            .join(User, ChatSession.user_id == User.id)
            .outerjoin(Message, Message.session_id == ChatSession.id)
            .outerjoin(msg_stats_sq, msg_stats_sq.c.session_id == ChatSession.id)
            .outerjoin(tool_stats_sq, tool_stats_sq.c.session_id == ChatSession.id)
            .group_by(
                ChatSession.id,
                User.onec_id,
                User.display_name,
                msg_stats_sq.c.user_count,
                msg_stats_sq.c.assistant_count,
                tool_stats_sq.c.tool_calls_count,
            )
        )
        if user_id:
            q = q.where(User.onec_id == user_id)
        if base_name:
            q = q.where(ChatSession.base_name == base_name)
        if agent:
            q = q.where(ChatSession.agent_name == agent)
        if from_:
            q = q.where(ChatSession.created_at >= from_)
        if to:
            q = q.where(ChatSession.created_at <= to)

        total = (await s.execute(select(func.count()).select_from(q.subquery()))).scalar() or 0

        rows = (
            await s.execute(
                q.order_by(desc(func.max(Message.created_at)), desc(ChatSession.id)).limit(limit).offset(offset)
            )
        ).all()

        items = [
            {
                "id": sess.id,
                "user_id": onec_id,
                "display_name": display or "",
                "base_name": sess.base_name,
                "agent_name": sess.agent_name,
                "skill_name": sess.skill_name,
                "title": sess.title,
                "created_at": sess.created_at.isoformat() if sess.created_at else None,
                "last_message_at": last_at.isoformat() if last_at else None,
                "message_count": count,
                "user_message_count": user_count,
                "assistant_message_count": assistant_count,
                "tool_calls_count": tool_calls_count,
            }
            for sess, onec_id, display, count, last_at, user_count, assistant_count, tool_calls_count in rows
        ]

    return {"total": total, "items": items}


@router.get("/sessions/{session_id}/messages")
async def session_messages(
    session_id: int,
    limit: int = Query(default=200, ge=1, le=2000),
) -> dict:
    """Полная история диалога (user/assistant, хронологически).

    limit — последние N сообщений (дефолт 200): длинные сессии не тащат весь
    контекст одним ответом. 404 — сессия не найдена.
    """
    async with SessionFactory() as s:
        row = (
            await s.execute(
                select(ChatSession, User.onec_id)
                .join(User, ChatSession.user_id == User.id)
                .where(ChatSession.id == session_id)
            )
        ).first()
        if row is None:
            raise HTTPException(status_code=404, detail=f"session not found: {session_id}")
        sess, onec_id = row

        # Последние limit сообщений, затем разворот в хронологический порядок.
        msg_rows = (
            (
                await s.execute(
                    select(Message).where(Message.session_id == session_id).order_by(Message.id.desc()).limit(limit)
                )
            )
            .scalars()
            .all()
        )
        messages = [
            {"role": m.role, "content": m.content, "created_at": m.created_at.isoformat() if m.created_at else None}
            for m in reversed(msg_rows)
        ]

    return {
        "session": {
            "id": sess.id,
            "user_id": onec_id,
            "base_name": sess.base_name,
            "agent_name": sess.agent_name,
            "skill_name": sess.skill_name,
            "title": sess.title,
            "created_at": sess.created_at.isoformat() if sess.created_at else None,
        },
        "messages": messages,
    }


@router.get("/sessions/{session_id}/rounds")
async def session_rounds(
    session_id: int,
    limit: int = Query(default=500, ge=1, le=2000),
) -> dict:
    """Трасс раундов сессии: шаги LLM + вызовы инструментов (админка).

    Источник — таблица agent_rounds, заполняется бэкендом по ходу агентской
    петли. Пусто для старых запросов (до введения таблицы) и тестовых юзеров.
    limit — последние N шагов; 404 — сессия не найдена.
    """
    async with SessionFactory() as s:
        sess = await s.get(ChatSession, session_id)
        if sess is None:
            raise HTTPException(status_code=404, detail=f"session not found: {session_id}")

        rows = (
            (
                await s.execute(
                    select(AgentRound)
                    .where(AgentRound.session_id == session_id)
                    .order_by(AgentRound.id.desc())
                    .limit(limit)
                )
            )
            .scalars()
            .all()
        )
        steps = [
            {
                "round_no": r.round_no,
                "step": r.step,
                "role": r.role,
                "tool_name": r.tool_name,
                "tool_args": r.tool_args,
                "content": r.content,
                "is_error": r.is_error,
                "created_at": r.created_at.isoformat() if r.created_at else None,
            }
            for r in reversed(rows)
        ]

    return {"session_id": session_id, "steps": steps}


@router.get("/sessions/{session_id}/stats")
async def session_stats(session_id: int) -> dict:
    """Детальная статистика сессии: сообщения, инструменты, токены.

    Возвращает агрегированные метрики для отображения в drawer админки.
    404 — сессия не найдена.
    """
    from app.db.models import ChatRequestLog

    async with SessionFactory() as s:
        sess = await s.get(ChatSession, session_id)
        if sess is None:
            raise HTTPException(status_code=404, detail=f"session not found: {session_id}")

        # Статистика сообщений по ролям
        msg_stats = (
            await s.execute(
                select(
                    func.count().filter(Message.role == "user").label("user_count"),
                    func.count().filter(Message.role == "assistant").label("assistant_count"),
                )
                .where(Message.session_id == session_id)
            )
        ).one()

        # Статистика инструментов: количество вызовов по именам
        tool_stats_rows = (
            await s.execute(
                select(
                    AgentRound.tool_name,
                    func.count().label("count"),
                    func.count().filter(AgentRound.is_error == True).label("error_count"),  # noqa: E712
                )
                .where(
                    AgentRound.session_id == session_id,
                    AgentRound.role == "tool",
                    AgentRound.tool_name.isnot(None),
                )
                .group_by(AgentRound.tool_name)
                .order_by(func.count().desc())
            )
        ).all()

        tool_stats = [
            {
                "name": tool_name,
                "count": count,
                "error_count": error_count or 0,
            }
            for tool_name, count, error_count in tool_stats_rows
        ]

        # Токены из chat_requests (если есть)
        tokens_row = (
            await s.execute(
                select(
                    func.coalesce(func.sum(ChatRequestLog.prompt_tokens), 0),
                    func.coalesce(func.sum(ChatRequestLog.completion_tokens), 0),
                    func.coalesce(func.sum(ChatRequestLog.total_tokens), 0),
                    func.count(),
                )
                .where(ChatRequestLog.session_id == session_id)
            )
        ).one()

        prompt_tokens, completion_tokens, total_tokens, requests_count = tokens_row

    return {
        "session_id": session_id,
        "messages": {
            "user": msg_stats.user_count or 0,
            "assistant": msg_stats.assistant_count or 0,
            "total": (msg_stats.user_count or 0) + (msg_stats.assistant_count or 0),
        },
        "tools": {
            "total_calls": sum(t["count"] for t in tool_stats),
            "total_errors": sum(t["error_count"] for t in tool_stats),
            "by_name": tool_stats,
        },
        "tokens": {
            "prompt": int(prompt_tokens or 0),
            "completion": int(completion_tokens or 0),
            "total": int(total_tokens or 0),
            "requests_count": requests_count or 0,
        },
    }
