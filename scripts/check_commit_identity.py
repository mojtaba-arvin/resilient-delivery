#!/usr/bin/env python3
"""Validate commit authors, committers, and co-author trailers for a GitHub PR."""
import argparse
import json
import os
import re
import sys
import urllib.error
import urllib.request
from urllib.parse import quote

NAME = "Mojtaba Arvin"
EMAIL = "m.arvin@live.com"
LOGIN = "mojtaba-arvin"
MARKER = "<!-- maintainer-directed-ai-work -->"
AUTO_LABEL = "allow-automation-commits"
AUTO_LOGINS = {"github-actions[bot]", "dependabot[bot]"}
BOT_MARKERS = re.compile(
    r"\[bot\]|\b(?:ai[\s_-]*agent|agent[\s_-]*bot|ai[\s_-]*assistant|"
    r"assistant[\s_-]*bot|copilot|claude[\s_-]*(?:code|ai|assistant)|"
    r"cursor[\s_-]*(?:ai|agent|bot)|windsurf[\s_-]*(?:ai|agent|bot)|"
    r"codex[\s_-]*(?:ai|agent|bot)|chatgpt|"
    r"gemini[\s_-]*(?:ai|assistant|bot)|"
    r"openai[\s_-]*(?:assistant|codex|gpt|agent|bot)|"
    r"gpt[\s_-]*(?:[0-9]+|agent|bot|assistant))\b",
    re.IGNORECASE,
)


def is_bot(name, email, login=None, account_type=None):
    if (account_type or "").lower() == "bot":
        return True
    if login and login.lower().endswith("[bot]"):
        return True
    # Ignore email domains: a real human contributor may work at an AI company.
    # Scan only the local part plus the GitHub-resolved name/login for explicit
    # agent/product identity markers; this remains a heuristic, not provenance proof.
    email_local = (email or "").split("@", 1)[0]
    return bool(BOT_MARKERS.search(" ".join((name or "", email_local, login or ""))))


def identity(account):
    account = account or {}
    return account.get("login"), account.get("type")


def validate(pr, commits):
    errors = []
    labels = {item.get("name", "") for item in pr.get("labels", [])}
    allow_auto = AUTO_LABEL in labels
    maintainer_work = MARKER in (pr.get("body") or "")
    maintainer_commit_seen = False

    for item in commits:
        commit = item.get("commit") or {}
        author = commit.get("author") or {}
        committer = commit.get("committer") or {}
        author_login, author_type = identity(item.get("author"))
        committer_login, committer_type = identity(item.get("committer"))
        author_name = author.get("name") or ""
        author_email = author.get("email") or ""
        committer_name = committer.get("name") or ""
        committer_email = committer.get("email") or ""
        sha = (item.get("sha") or "unknown")[:12]

        if not author_name or not author_email:
            errors.append(sha + ": missing author name/email")
        if not committer_name or not committer_email:
            errors.append(sha + ": missing committer name/email")

        author_is_bot = is_bot(author_name, author_email, author_login, author_type)
        committer_is_bot = is_bot(
            committer_name, committer_email, committer_login, committer_type
        )
        genuine_automation = (
            allow_auto
            and author_login in AUTO_LOGINS
            and author_login == committer_login
            and author_type == "Bot"
            and committer_type == "Bot"
            and author_is_bot
            and committer_is_bot
            and author_name == committer_name
            and author_email.lower() == committer_email.lower()
        )

        if author_is_bot and not genuine_automation:
            errors.append(
                f"{sha}: bot/agent author rejected: "
                f"{author_name!r} <{author_email}> login={author_login!r}"
            )
        if committer_is_bot and not genuine_automation:
            errors.append(
                f"{sha}: bot/agent committer rejected: "
                f"{committer_name!r} <{committer_email}> "
                f"login={committer_login!r}"
            )

        if author_login == LOGIN:
            maintainer_commit_seen = True
            if author_name != NAME or author_email.lower() != EMAIL.lower():
                errors.append(
                    f"{sha}: maintainer author must use {NAME} <{EMAIL}>, "
                    f"got {author_name!r} <{author_email}>"
                )
        elif author_email.lower() == EMAIL.lower():
            errors.append(
                f"{sha}: maintainer email must resolve to {LOGIN}, "
                f"not {author_login!r}"
            )

        if committer_login == LOGIN:
            if committer_name != NAME or committer_email.lower() != EMAIL.lower():
                errors.append(
                    f"{sha}: maintainer committer must use {NAME} <{EMAIL}>, "
                    f"got {committer_name!r} <{committer_email}>"
                )
        elif committer_email.lower() == EMAIL.lower():
            errors.append(
                f"{sha}: maintainer committer email must resolve to {LOGIN}, "
                f"not {committer_login!r}"
            )

        # GitHub's web-flow account is a transport committer, not the author.
        # Preserve that distinction; do not relabel the human author.
        if committer_login == "web-flow" and committer_is_bot:
            errors.append(f"{sha}: invalid web-flow committer metadata")

        for line in (commit.get("message") or "").splitlines():
            if line.lower().startswith("co-authored-by:"):
                trailer_identity = line.split(":", 1)[1].strip()
                if is_bot(trailer_identity, ""):
                    errors.append(
                        f"{sha}: bot/AI Co-authored-by trailer rejected: "
                        f"{trailer_identity!r}"
                    )

    if maintainer_work and not maintainer_commit_seen:
        errors.append(
            "maintainer-directed AI work marker requires at least one "
            "commit authored by mojtaba-arvin"
        )
    return errors


def get_json(url, token):
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": "Bearer " + token,
            "X-GitHub-Api-Version": "2022-11-28",
            "User-Agent": "commit-identity-policy-check",
        },
    )
    with urllib.request.urlopen(request, timeout=30) as response:
        return json.loads(response.read().decode())


def get_pr_commits(base_url, pr, pr_number, token, fetch_json=get_json):
    """Return only commits introduced by this PR relative to the live base ref."""
    base_info = pr.get("base") or {}
    head_info = pr.get("head") or {}
    base_ref = base_info.get("ref")
    base_repo = (base_info.get("repo") or {}).get("full_name")
    head_repo_info = head_info.get("repo") or {}
    head_repo = head_repo_info.get("full_name")
    head_owner = (head_repo_info.get("owner") or {}).get("login")
    head_ref = head_info.get("ref")
    head_sha = head_info.get("sha")

    if not base_ref or not base_repo or not head_repo or not head_sha:
        raise RuntimeError("PR base/head repository metadata is incomplete; refusing to pass")
    if base_repo.rstrip("/").lower() != base_url.rsplit("/repos/", 1)[-1].lower():
        raise RuntimeError("PR base repository does not match the validator repository")

    base_ref_url = base_url + "/git/ref/heads/" + quote(base_ref, safe="")
    base_before = fetch_json(base_ref_url, token)
    base_sha = ((base_before.get("object") or {}).get("sha"))
    if not base_sha:
        raise RuntimeError("GitHub did not return the live base branch SHA")

    if head_repo.lower() == base_repo.lower():
        compare_head = head_sha
    else:
        if not head_owner or not head_ref:
            raise RuntimeError("Fork PR head metadata is incomplete; refusing to pass")
        compare_head = head_owner + ":" + head_ref

    commits = []
    expected_total = None
    for page in range(1, 4):
        compare_url = (
            base_url
            + "/compare/"
            + base_sha
            + "..."
            + quote(compare_head, safe=":")
            + f"?per_page=100&page={page}"
        )
        comparison = fetch_json(compare_url, token)
        if not isinstance(comparison, dict):
            raise RuntimeError("GitHub returned an invalid commit comparison")
        returned_base = (comparison.get("base_commit") or {}).get("sha")
        returned_head = (comparison.get("head_commit") or {}).get("sha")
        if returned_base != base_sha:
            raise RuntimeError("GitHub comparison omitted or changed the base SHA; refusing to pass")
        if returned_head != head_sha:
            raise RuntimeError("GitHub comparison omitted or changed the exact PR head SHA; refusing to pass")
        batch = comparison.get("commits")
        total = comparison.get("total_commits")
        if not isinstance(batch, list) or not isinstance(total, int):
            raise RuntimeError("GitHub comparison omitted commit pagination metadata")
        if expected_total is None:
            expected_total = total
        elif total != expected_total:
            raise RuntimeError("GitHub comparison changed while paginating; refusing to pass")
        commits.extend(batch)
        if len(batch) < 100:
            break

    if expected_total is None or expected_total > 250 or len(commits) != expected_total:
        raise RuntimeError("GitHub comparison commit list is incomplete or exceeds 250 commits")
    if not commits or commits[-1].get("sha") != head_sha:
        raise RuntimeError("GitHub comparison commit list does not terminate at the exact PR head SHA")

    base_after = fetch_json(base_ref_url, token)
    if ((base_after.get("object") or {}).get("sha")) != base_sha:
        raise RuntimeError("Base branch moved during identity validation; rerun required")
    pr_after = fetch_json(base_url + "/pulls/" + str(pr_number), token)
    if ((pr_after.get("head") or {}).get("sha")) != head_sha:
        raise RuntimeError("PR head moved during identity validation; rerun required")
    return commits, base_sha


def self_test():
    def item(
        author_name,
        author_email,
        author_login,
        author_type,
        message="feat: test",
        committer_name=None,
        committer_email=None,
        committer_login=None,
        committer_type="User",
    ):
        return {
            "sha": "a" * 40,
            "commit": {
                "author": {"name": author_name, "email": author_email},
                "committer": {
                    "name": committer_name or author_name,
                    "email": committer_email or author_email,
                },
                "message": message,
            },
            "author": {"login": author_login, "type": author_type}
            if author_login
            else None,
            "committer": {
                "login": committer_login or author_login,
                "type": committer_type,
            }
            if (committer_login or author_login)
            else None,
        }

    no_labels = {"body": "", "labels": []}
    assert not validate(
        no_labels, [item(NAME, EMAIL, LOGIN, "User")]
    )
    assert not validate(
        no_labels,
        [item("External Human", "x@example.org", "human", "User")],
    )
    assert not validate(
        no_labels,
        [
            item(
                "External Human",
                "x@example.org",
                "human",
                "User",
                committer_name="GitHub",
                committer_email="noreply@github.com",
                committer_login="web-flow",
            )
        ],
    )
    assert validate(
        no_labels, [item("Copilot", "bot@example.org", "copilot[bot]", "Bot")]
    )
    assert validate(
        no_labels,
        [
            item(
                "External Human",
                "x@example.org",
                "human",
                "User",
                committer_name="github-actions[bot]",
                committer_email="bot@users.noreply.github.com",
                committer_login="github-actions[bot]",
                committer_type="Bot",
            )
        ],
    )
    bot_trailer = (
        "feat: test\nCo-authored-by: Copilot "
        "<copilot[bot]@users.noreply.github.com>"
    )
    assert validate(
        no_labels,
        [item("External Human", "x@example.org", "human", "User", bot_trailer)],
    )
    assert not validate(
        {"body": MARKER, "labels": []},
        [item(NAME, EMAIL, LOGIN, "User")],
    )
    assert not validate(
        {"body": MARKER, "labels": []},
        [
            item(NAME, EMAIL, LOGIN, "User"),
            item("Other Human", "x@example.org", "human", "User"),
        ],
    )
    assert validate(
        {"body": MARKER, "labels": []},
        [item("Other Human", "x@example.org", "human", "User")],
    )
    assert validate(
        no_labels, [item(NAME, "wrong@example.org", LOGIN, "User")]
    )
    assert validate(
        no_labels,
        [
            item(
                "External Human",
                "x@example.org",
                "human",
                "User",
                committer_name=NAME,
                committer_email=EMAIL,
                committer_login="human",
            )
        ],
    )
    # A maintainer may be the committer of a commit authored by another
    # human; the valid maintainer committer must not fall through to the
    # mismatched-email rejection branch.
    assert not validate(
        no_labels,
        [
            item(
                "External Human",
                "x@example.org",
                "human",
                "User",
                committer_name=NAME,
                committer_email=EMAIL,
                committer_login=LOGIN,
            )
        ],
    )
    # A maintainer committer must still use the maintainer's verified name/email.
    assert validate(
        no_labels,
        [
            item(
                "External Human",
                "x@example.org",
                "human",
                "User",
                committer_name=NAME,
                committer_email="wrong@example.org",
                committer_login=LOGIN,
            )
        ],
    )
    automation = item(
        "github-actions[bot]",
        "41898282+github-actions[bot]@users.noreply.github.com",
        "github-actions[bot]",
        "Bot",
        committer_name="github-actions[bot]",
        committer_email="41898282+github-actions[bot]@users.noreply.github.com",
        committer_login="github-actions[bot]",
        committer_type="Bot",
    )
    assert not validate(
        {"body": "", "labels": [{"name": AUTO_LABEL}]}, [automation]
    )
    assert validate(
        no_labels, [automation]
    )
    dependabot = item(
        "dependabot[bot]",
        "49699333+dependabot[bot]@users.noreply.github.com",
        "dependabot[bot]",
        "Bot",
        committer_name="dependabot[bot]",
        committer_email="49699333+dependabot[bot]@users.noreply.github.com",
        committer_login="dependabot[bot]",
        committer_type="Bot",
    )
    assert not validate(
        {"body": "", "labels": [{"name": AUTO_LABEL}]}, [dependabot]
    )
    assert validate(no_labels, [dependabot])
    mismatched_automation = item(
        "github-actions[bot]",
        "41898282+github-actions[bot]@users.noreply.github.com",
        "github-actions[bot]",
        "Bot",
        committer_name=NAME,
        committer_email=EMAIL,
        committer_login=LOGIN,
    )
    assert validate(
        {"body": "", "labels": [{"name": AUTO_LABEL}]},
        [mismatched_automation],
    )
    assert not validate(
        no_labels, [item("GPTools Human", "human@example.org", "human", "User")]
    )
    # Do not reject a real human merely because their employer email domain
    # contains "openai" or their name is Claude.
    assert not validate(
        no_labels,
        [item("OpenAI Engineer", "engineer@openai.com", "openai-engineer", "User")],
    )
    assert not validate(
        no_labels,
        [item("Claude Martin", "claude.martin@example.org", "claude-martin", "User")],
    )
    # Explicit AI product/agent identities remain prohibited.
    assert validate(
        no_labels,
        [item("OpenAI Assistant", "assistant@openai.com", "openai-assistant", "User")],
    )
    assert validate(
        no_labels,
        [item("Claude Code", "claude-code@example.org", "claude-code", "User")],
    )
    # Compare against the live base ref, not a stale pull_request.base.sha.
    # A bot-authored commit already on main must not be reclassified as PR work.
    human_pr_commit = item("External Human", "x@example.org", "human", "User")
    human_pr_commit["sha"] = "head-sha"
    bot_pr_commit = item(
        "mojtaba-repository-automation[bot]",
        "365439602+mojtaba-repository-automation[bot]@users.noreply.github.com",
        "mojtaba-repository-automation[bot]",
        "Bot",
    )
    bot_pr_commit["sha"] = "head-sha"
    pr_fixture = {
        "base": {"ref": "main", "repo": {"full_name": "owner/repo"}},
        "head": {
            "ref": "feature/identity-check",
            "sha": "head-sha",
            "repo": {"full_name": "owner/repo", "owner": {"login": "owner"}},
        },
    }

    def comparison_fetch(comparison, base_after="base-sha", head_after="head-sha"):
        def fake_get(url, _token):
            if url.endswith("/git/ref/heads/main"):
                comparison_fetch.base_reads += 1
                sha = "base-sha" if comparison_fetch.base_reads == 1 else base_after
                return {"object": {"sha": sha}}
            if "/compare/" in url:
                comparison_fetch.compare_url = url
                return comparison
            if url.endswith("/pulls/7"):
                return {"head": {"sha": head_after}}
            raise AssertionError("unexpected test URL: " + url)
        comparison_fetch.base_reads = 0
        comparison_fetch.compare_url = ""
        return fake_get

    base_only_comparison = {
        "base_commit": {"sha": "base-sha"},
        "head_commit": {"sha": "head-sha"},
        "total_commits": 1,
        "commits": [human_pr_commit],
    }
    fake_get = comparison_fetch(base_only_comparison)
    compared, compared_base = get_pr_commits(
        "https://api.github.com/repos/owner/repo", pr_fixture, 7, "token", fake_get
    )
    assert compared_base == "base-sha"
    assert compared == [human_pr_commit]
    assert not validate(no_labels, compared)
    assert "/compare/base-sha...head-sha" in comparison_fetch.compare_url

    fork_pr_fixture = {
        "base": {"ref": "main", "repo": {"full_name": "owner/repo"}},
        "head": {
            "ref": "feature/identity-check",
            "sha": "fork-head-sha",
            "repo": {"full_name": "contributor/repo", "owner": {"login": "contributor"}},
        },
    }
    fork_human_pr_commit = dict(human_pr_commit)
    fork_human_pr_commit["sha"] = "fork-head-sha"
    fork_comparison = {
        "base_commit": {"sha": "base-sha"},
        "head_commit": {"sha": "fork-head-sha"},
        "total_commits": 1,
        "commits": [fork_human_pr_commit],
    }
    fork_fetch = comparison_fetch(fork_comparison, head_after="fork-head-sha")
    fork_commits, _ = get_pr_commits(
        "https://api.github.com/repos/owner/repo",
        fork_pr_fixture,
        7,
        "token",
        fork_fetch,
    )
    assert fork_commits == [fork_human_pr_commit]
    assert "/compare/base-sha...contributor:feature%2Fidentity-check" in comparison_fetch.compare_url

    pr_bot_comparison = {
        "base_commit": {"sha": "base-sha"},
        "head_commit": {"sha": "head-sha"},
        "total_commits": 2,
        "commits": [human_pr_commit, bot_pr_commit],
    }
    compared, _ = get_pr_commits(
        "https://api.github.com/repos/owner/repo",
        pr_fixture,
        7,
        "token",
        comparison_fetch(pr_bot_comparison),
    )
    assert validate(no_labels, compared), "PR-introduced bot commits must remain rejected"

    try:
        get_pr_commits(
            "https://api.github.com/repos/owner/repo",
            pr_fixture,
            7,
            "token",
            comparison_fetch({
                "base_commit": {"sha": "base-sha"},
                "head_commit": {"sha": "head-sha"},
                "total_commits": 2,
                "commits": [human_pr_commit],
            }),
        )
    except RuntimeError as error:
        assert "incomplete" in str(error)
    else:
        raise AssertionError("incomplete compare pagination unexpectedly passed")

    try:
        get_pr_commits(
            "https://api.github.com/repos/owner/repo",
            pr_fixture,
            7,
            "token",
            comparison_fetch({
                "base_commit": {"sha": "base-sha"},
                "head_commit": {"sha": "different-head"},
                "total_commits": 1,
                "commits": [human_pr_commit],
            }),
        )
    except RuntimeError as error:
        assert "exact PR head SHA" in str(error)
    else:
        raise AssertionError("mismatched compare head metadata unexpectedly passed")

    try:
        get_pr_commits(
            "https://api.github.com/repos/owner/repo",
            pr_fixture,
            7,
            "token",
            comparison_fetch({"total_commits": 1, "commits": [human_pr_commit]}),
        )
    except RuntimeError as error:
        assert "omitted or changed the base SHA" in str(error)
    else:
        raise AssertionError("missing compare base metadata unexpectedly passed")

    try:
        get_pr_commits(
            "https://api.github.com/repos/owner/repo",
            pr_fixture,
            7,
            "token",
            comparison_fetch(base_only_comparison, base_after="moved-base"),
        )
    except RuntimeError as error:
        assert "Base branch moved" in str(error)
    else:
        raise AssertionError("moving base branch unexpectedly passed")

    try:
        get_pr_commits(
            "https://api.github.com/repos/owner/repo",
            pr_fixture,
            7,
            "token",
            comparison_fetch(base_only_comparison, head_after="moved-head"),
        )
    except RuntimeError as error:
        assert "PR head moved" in str(error)
    else:
        raise AssertionError("moving PR head unexpectedly passed")

    print("PASS: commit identity policy self-tests")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--repository", default=os.getenv("GITHUB_REPOSITORY"))
    parser.add_argument(
        "--pr-number", type=int, default=int(os.getenv("PR_NUMBER", "0"))
    )
    parser.add_argument("--token", default=os.getenv("GITHUB_TOKEN"))
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()

    if args.self_test:
        self_test()
    if not (args.repository and args.pr_number and args.token):
        if args.self_test and not args.pr_number:
            return 0
        parser.error("--repository, --pr-number and --token are required")

    base = "https://api.github.com/repos/" + args.repository
    pr = get_json(base + "/pulls/" + str(args.pr_number), args.token)
    commits, live_base_sha = get_pr_commits(
        base, pr, args.pr_number, args.token
    )
    if not commits:
        print("ERROR: empty PR-introduced commit list; refusing to pass")
        return 2
    errors = validate(pr, commits)
    print(
        f"Checked {len(commits)} PR-introduced commits in "
        f"{args.repository}#{args.pr_number} relative to live base {live_base_sha[:12]}"
    )
    if errors:
        print("\n".join("ERROR: " + error for error in errors))
        return 1
    print("PASS: no prohibited bot/agent authors, committers, or co-author trailers")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except urllib.error.HTTPError as error:
        print(
            f"ERROR: GitHub API HTTP {error.code}: {error.reason}",
            file=sys.stderr,
        )
        sys.exit(2)
    except (urllib.error.URLError, TimeoutError, ValueError, RuntimeError) as error:
        print(f"ERROR: identity validation incomplete: {error}", file=sys.stderr)
        sys.exit(2)
